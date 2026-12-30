#!/usr/bin/env python3
"""Exercise two trusted, unpacked macOS con bundles against disposable state."""

import argparse
from contextlib import ExitStack, contextmanager
import json
import plistlib
import re
import subprocess as sp
import tempfile
import time
import uuid
from pathlib import Path
from typing import NamedTuple


class Build(NamedTuple):
    version: tuple[int, int, int]
    number: int
    label: str
    beta: int


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def verify(app, channel):
    bundle_id = {"beta": "co.nowledge.con.beta", "stable": "co.nowledge.con"}[channel]
    sp.run(
        [
            "codesign",
            "--verify",
            "--strict",
            "--deep",
            f'-R=anchor apple generic and certificate leaf[subject.OU] = JMU55RJW2K and identifier "{bundle_id}"',
            app,
        ],
        check=True,
    )
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    check(
        info["CFBundleIdentifier"] == bundle_id
        and info["ConReleaseChannel"] == channel,
        "unexpected bundle channel",
    )
    check(info["CFBundleExecutable"] == "con", "unexpected application executable")
    for name in ("con", "con-cli"):
        binary = app / "Contents/MacOS" / name
        check(
            binary.resolve() == binary and binary.is_file(),
            "expected a bundled executable",
        )
    version = sp.check_output(
        [app / "Contents/MacOS/con-cli", "--version"],
        env={"PATH": "/usr/bin:/bin"},
        timeout=10,
        text=True,
    ).strip()
    match = re.fullmatch(r"con-cli (\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?", version)
    check(match and bool(match[4]) == (channel == "beta"), "unexpected CLI channel")
    check(
        ".".join(match.groups()[:3]) == info["CFBundleShortVersionString"],
        "CLI and app disagree",
    )
    return Build(
        tuple(map(int, match.groups()[:3])),
        int(info["CFBundleVersion"]),
        version,
        int(match[4] or 0),
    )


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


@contextmanager
def running(app, root, phase):
    binary = app / "Contents/MacOS"
    sock = root / f"{phase}.sock"
    env = dict(
        PATH="/usr/bin:/bin:/usr/sbin:/sbin",
        HOME=str(root),
        CFFIXED_USER_HOME=str(root),
        ZDOTDIR=str(root),
        HISTFILE="/dev/null",
        TMPDIR=str(root) + "/",
        SHELL="/bin/zsh",
        CON_SOCKET_PATH=str(sock),
        CON_SESSION_PATH=str(root / "session.json"),
        CON_HISTORY_PATH=str(root / "history.json"),
        CON_CONVERSATIONS_DIR=str(root / "conversations"),
        CON_LOG_FILE=str(root / f"{phase}.log"),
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

    with (root / f"{phase}.output").open("w") as log:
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
            yield cli
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                process.wait(timeout=10)
            except sp.TimeoutExpired:
                process.kill()
                process.wait()
                raise


def boot(app, root, phase, expected=None):
    state = root / "session.json"
    with running(app, root, phase) as cli:
        ident = cli("identify")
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
                    and tabs[0]["layout"]["second"]["surfaces"][0]["title"] == marker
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
        check(expected is None or snapshot == expected, "layout or identity changed")
        return snapshot


def overlapping(owner, guest, root, phase):
    """A surviving secondary must never promote a stale snapshot on owner exit."""
    import fcntl

    state = root / "session.json"
    history = root / "history.json"
    saved = json.loads(state.read_bytes())["tabs"]
    ids = {row["conversation_id"] for row in saved}
    original_history = history.read_bytes()

    def assert_ownership(locked):
        for file in (state, history):
            with file.with_suffix(".json.writer.lock").open("rb") as lease:
                try:
                    fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    check(locked, "secondary claimed the writer lock")
                else:
                    check(not locked, "owner missing writer lock")

    with ExitStack() as owner_stack:
        primary = owner_stack.enter_context(running(owner, root, phase + "-owner"))
        check(len(primary("tabs", "list")["tabs"]) == 2, "owner did not restore")
        assert_ownership(True)
        with running(guest, root, phase + "-guest") as secondary:
            tabs = secondary("tabs", "list")["tabs"]
            check(
                len(tabs) == 1 and tabs[0]["conversation_id"] not in ids,
                "secondary cloned the saved session",
            )
            secondary("tabs", "new")
            check(
                len(secondary("tabs", "list")["tabs"]) == 2, "guest did not create tab"
            )
            assert_ownership(True)
            owner_stack.close()
            assert_ownership(False)
            saved_bytes = state.read_bytes()
            secondary("tabs", "new")
            check(
                len(secondary("tabs", "list")["tabs"]) == 3, "guest stopped responding"
            )
            time.sleep(1)
            assert_ownership(False)
            check(state.read_bytes() == saved_bytes, "guest wrote after owner exit")
            with running(owner, root, phase + "-reopened") as reopened:
                assert_ownership(True)
                restored = reopened("tabs", "list")
                check(
                    [t["conversation_id"] for t in restored["tabs"]]
                    == [t["conversation_id"] for t in saved]
                    and restored["active_tab_index"] == 2
                    and restored["tabs"][0]["pane_count"] == 2,
                    "reopened process did not restore the original work",
                )
                check(
                    len(secondary("tabs", "list")["tabs"]) == 3,
                    "guest lost its private session",
                )
            assert_ownership(False)
            saved_bytes = state.read_bytes()
    check(state.read_bytes() == saved_bytes, "guest wrote at shutdown")
    check(history.read_bytes() == original_history, "secondary changed history")
    check(
        {row["conversation_id"] for row in json.loads(state.read_bytes())["tabs"]}
        == ids,
        "secondary replaced saved tabs",
    )
    print(f"{phase}: separate sessions and writer ownership preserved")


def validate_transition(before, after, to_stable):
    if to_stable:
        # Build counters belong to separate feeds. Compare release versions.
        check(
            after.version >= before.version, "Stable would downgrade the current Beta"
        )
    else:
        check(after.number > before.number, "expected increasing signed build numbers")
        check(
            (after.version, after.beta) > (before.version, before.beta),
            "expected a newer Beta version",
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("previous", "candidate"):
        parser.add_argument(arg, type=Path)
    parser.add_argument(
        "--to-stable",
        action="store_true",
        help="require a Stable destination and rehearse rollback to Beta",
    )
    parser.add_argument(
        "--overlap",
        action="store_true",
        help="also exercise simultaneous channels in both launch orders",
    )
    args = parser.parse_args()
    old, new = args.previous.resolve(), args.candidate.resolve()
    before = verify(old, "beta")
    after = verify(new, "stable" if args.to_stable else "beta")
    validate_transition(before, after, args.to_stable)
    print(f"{before.label} -> {after.label} -> {before.label}")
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
        original_config = conf.read_bytes()
        link = root / ".local/bin/con-cli"
        link.parent.mkdir(parents=True)
        link.symlink_to(old / "Contents/MacOS/con-cli")
        expected = boot(old, root, "seed")
        records = seed_messages(
            root, json.loads((root / "session.json").read_text())["tabs"]
        )
        for phase, app in (("upgrade", new), ("rollback", old)):
            boot(app, root, phase, expected)
            check(conf.read_bytes() == original_config, "user config changed")
            check(
                link.is_symlink() and link.readlink() == old / "Contents/MacOS/con-cli",
                "launch took ownership of the existing CLI link",
            )
            check(
                json.loads(history.read_text())["input_history"] == entries,
                "input history changed",
            )
            for path, record in records.items():
                check(json.loads(path.read_text()) == record, "conversation modified")
            print(
                f"{phase}: layout, focus, mobile IDs, input history and conversations preserved"
            )

        if args.overlap:
            overlapping(old, new, root, "previous-first")
            overlapping(new, old, root, "candidate-first")
            for path, record in records.items():
                check(
                    json.loads(path.read_text()) == record,
                    "overlap modified conversation",
                )


if __name__ == "__main__":
    main()
