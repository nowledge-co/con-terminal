#!/usr/bin/env python3
"""Exercise two trusted, unpacked macOS beta releases against disposable state."""

import argparse
import json
import plistlib
import subprocess as sp
import tempfile
import time
import uuid
from pathlib import Path


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def verify(app):
    sp.run(
        [
            "codesign",
            "--verify",
            "--strict",
            "--deep",
            '-R=anchor apple generic and certificate leaf[subject.OU] = JMU55RJW2K and identifier "co.nowledge.con.beta"',
            app,
        ],
        check=True,
    )
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    check(info["CFBundleIdentifier"] == "co.nowledge.con.beta", "expected con Beta")
    return int(info["CFBundleVersion"])


def seed_messages(root, tabs):
    # Empty conversations are intentionally not saved and get new IDs at boot.
    folder = root / "conversations"
    folder.mkdir(exist_ok=True)
    messages = {}
    for index, tab in enumerate(tabs):
        key = str(uuid.UUID(tab["conversation_id"]))
        stamp = "2026-01-01T00:00:00Z"
        message = dict(
            id=str(uuid.uuid4()),
            role="User",
            content=f"fixture {index}",
            steps=[],
            timestamp=stamp,
        )
        record = dict(id=key, created_at=stamp, messages=[message])
        path = folder / f"{key}.json"
        path.write_text(json.dumps(record))
        messages[path] = record
    check(len(messages) == 2, "tabs share a conversation")
    return messages


def boot(app, root, phase, expected=None):
    binary = app / "Contents/MacOS"
    sock = root / f"{phase}.sock"
    state = root / "session.json"
    env = dict(
        PATH="/usr/bin:/bin:/usr/sbin:/sbin",
        HOME=str(root),
        CFFIXED_USER_HOME=str(root),
        ZDOTDIR=str(root),
        HISTFILE="/dev/null",
        TMPDIR=str(root) + "/",
        SHELL="/bin/zsh",
        CON_SOCKET_PATH=str(sock),
        CON_SESSION_PATH=str(state),
        CON_HISTORY_PATH=str(root / "history.json"),
        CON_CONVERSATIONS_DIR=str(root / "conversations"),
        CON_LOG_FILE=str(root / "log"),
    )

    def cli(*args):
        return json.loads(
            sp.check_output(
                [binary / "con-cli", "--socket", sock, "--json", *args],
                env=env,
                cwd=root,
                timeout=15,
            )
        )

    with (root / "output").open("w") as log:
        process = sp.Popen([binary / "con"], env=env, cwd=root, stdout=log, stderr=log)
        try:
            deadline = time.monotonic() + 20
            while not sock.exists():
                check(
                    process.poll() is None and time.monotonic() < deadline,
                    "isolated socket unavailable",
                )
                time.sleep(0.1)
            ident = cli("identify")
            check(ident["socket_path"] == str(sock), "wrong control socket")
            count = 1 if phase == "seed" else 2
            check(
                len(cli("tabs", "list")["tabs"]) == count
                and ident["active_tab_index"] == count,
                "tab selection changed",
            )
            panes = cli("panes", "list", "--tab", "1")["panes"]
            check(len(panes) == count, "unexpected split layout")
            if phase == "seed":
                for action, title, option in (
                    ("split", "build", ["--location", "right"]),
                    ("create", "notes", ["--background"]),
                ):
                    cli(
                        "surfaces",
                        action,
                        "--tab",
                        "1",
                        "--pane-id",
                        "0",
                        "--title",
                        title,
                        *option,
                        "--wait",
                    )
                cli("tabs", "new")
            rows = cli("surfaces", "list", "--tab", "1")["surfaces"]
            check(len(rows) == 3, "missing stacked surface")
            names = {row["title"]: row for row in rows}
            title = "reviewed" if phase == "rollback" else "notes"
            hidden = names[title]
            visible = names[
                {"seed": "build", "upgrade": "build-seed", "rollback": "build-upgrade"}[
                    phase
                ]
            ]
            check(
                not hidden["is_active"]
                and hidden["pane_id"] == 0
                and visible["is_focused_pane"],
                "focus or hidden surface changed",
            )
            if phase == "upgrade":
                cli(
                    "surfaces",
                    "rename",
                    "--tab",
                    "1",
                    "--surface-id",
                    str(hidden["surface_id"]),
                    "reviewed",
                )
            # Demand a fresh write on rollback too. An untouched old JSON file
            # cannot establish that the older process restored its contents.
            marker = f"build-{phase}"
            cli(
                "surfaces",
                "rename",
                "--tab",
                "1",
                "--surface-id",
                str(visible["surface_id"]),
                marker,
            )
            deadline = time.monotonic() + 12
            while time.monotonic() < deadline:
                if state.exists():
                    tabs = json.loads(state.read_text())["tabs"]
                    if (
                        len(tabs) == 2
                        and tabs[0]["layout"]["second"]["surfaces"][0]["title"]
                        == marker
                    ):
                        break
                time.sleep(0.1)
            else:
                raise RuntimeError("session writer did not persist the new title")
            snapshot = [
                (t["conversation_id"], t["focused_pane_id"], t["layout"]) for t in tabs
            ]
            split = snapshot[0][2]
            split["second"]["surfaces"][0]["title"] = "build"
            check(
                split["first"]["surfaces"][1]["title"]
                == ("notes" if phase == "seed" else "reviewed"),
                "hidden title not persisted",
            )
            split["first"]["surfaces"][1]["title"] = "notes"
            surfaces = (
                split["first"]["surfaces"]
                + split["second"]["surfaces"]
                + snapshot[1][2]["surfaces"]
            )
            check(
                len({uuid.UUID(s["mobile_id"]) for s in surfaces}) == 4,
                "invalid mobile identities",
            )
            check(
                expected is None or snapshot == expected, "layout or identity changed"
            )
            return snapshot
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                process.wait(timeout=10)
            except sp.TimeoutExpired:
                process.kill()
                process.wait()
                raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("previous", "candidate"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    old, new = args.previous.resolve(), args.candidate.resolve()
    check(verify(old) < verify(new), "expected increasing signed build numbers")
    with tempfile.TemporaryDirectory(prefix="con-upgrade-", dir="/tmp") as temp:
        root = Path(temp)
        conf = root / "Library/Application Support/con/con.conf"
        conf.parent.mkdir(parents=True)
        conf.write_text(
            "con.version = 1\ncommand = /bin/cat\ncon.appearance.resume_agent_sessions = false\ncon.appearance.restore_terminal_text = false\n"
        )
        history = root / "history.json"
        entries = ["before upgrade", "中文 test"]
        history.write_text(json.dumps({"input_history": entries}))
        expected = boot(old, root, "seed")
        records = seed_messages(
            root, json.loads((root / "session.json").read_text())["tabs"]
        )
        for phase, app in (("upgrade", new), ("rollback", old)):
            boot(app, root, phase, expected)
            check(
                json.loads(history.read_text())["input_history"] == entries,
                "input history changed",
            )
            for path, record in records.items():
                check(json.loads(path.read_text()) == record, "conversation modified")
            print(
                f"{phase}: layout, focus, mobile IDs, input history and conversations preserved"
            )


if __name__ == "__main__":
    main()
