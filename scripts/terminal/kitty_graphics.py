"""Local visual acceptance for static Kitty images. Run in a fresh con pane."""

import argparse
import json
import os
from pathlib import Path
import secrets
import sys

HOSTS = ("macos", "windows", "windows-wsl", "linux-x11", "linux-wayland", "wslg")


def command(params, data=""):
    return f"\033_G{params}{';' if data else ''}{data}\033\\"


def image(slot, index, params, data):
    return f"\033[4;{2 + 10 * slot}H" + command(
        f"a=T,i={index},p=1,c=8,r=3,C=1,q=2,{params}", data
    )


def stages(index):
    rgb = "f=24,s=2,v=1"
    rgba = "f=32,s=1,v=1"
    yield (
        "initial",
        "Red/green | green | translucent red",
        image(0, index, rgb + ",m=1", "/wAA")
        + command("m=0", "AP8A")
        + image(1, index + 1, rgb + ",x=1,y=0,w=1,h=1", "/wAAAP8A")
        + image(2, index + 2, rgba, "/wAAgA=="),
    )
    yield ("replace", "Red/green | green | blue", image(2, index + 2, rgba, "AAD//w=="))
    yield ("delete", "Red/green | blank | blue", delete(index + 1))


def delete(index):
    return command(f"a=d,d=I,i={index},q=2")


def observe(host):
    first = 1 + secrets.randbelow(2**30)
    observations = {}
    try:
        print("\033[?1049h\033[2J", end="", flush=True)
        for key, expected, payload in stages(first):
            print(f"{payload}\033[2;1H\033[2K{expected}", end="")
            while True:
                reply = (
                    input("\033[8;1H\033[2KMatches? [y/n/s to skip] ").lower().strip()
                )
                if reply in ("y", "n", "s"):
                    break
            size = os.get_terminal_size()
            observations[key] = {
                "result": {"y": "pass", "n": "fail", "s": "skipped"}[reply],
                "columns": size.columns,
                "rows": size.lines,
            }
    finally:
        print(
            "".join(delete(first + i) for i in range(3)) + "\033[?1049l",
            end="",
            flush=True,
        )
    return {"host": host, "observations": observations}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", required=True, choices=HOSTS)
    parser.add_argument("--report", type=Path, help="write a new local JSON file")
    args = parser.parse_args()
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        parser.error("run directly in a terminal")
    width, height = os.get_terminal_size()
    if width < 40 or height < 10:
        parser.error("use at least 40 columns and 10 rows")
    try:
        result = observe(args.host)
    except (KeyboardInterrupt, EOFError):
        return 130
    if args.report:
        with args.report.open("x", encoding="utf-8") as output:
            json.dump(result, output, indent=2)
            output.write("\n")
    results = [row["result"] for row in result["observations"].values()]
    print("Static Kitty images:", ", ".join(results))
    return 1 if "fail" in results else 2 if "skipped" in results else 0


if __name__ == "__main__":
    sys.exit(main())
