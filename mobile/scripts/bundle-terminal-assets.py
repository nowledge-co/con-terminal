#!/usr/bin/env python3
"""Stage terminal artwork and fonts from the same sources as the desktop."""
from pathlib import Path
import shutil
import sys

root = Path(__file__).resolve().parents[2]
destination = Path(sys.argv[1])
destination.mkdir(parents=True, exist_ok=True)
web = root / "crates/con-remote/web"
font = root / "assets/fonts/openmono"
resources = {
    "openmono-nerd.woff2": font / "OpenMonoNerd-Regular.woff2",
    "openmono-license.txt": font / "OFL.txt",
    "phosphor-license.txt": root / "assets/icons/phosphor/LICENSE.txt",
    "lobehub-license.txt": root / "assets/icons/providers/LICENSE.lobehub.txt",
}
for extension in ("png", "webp"):
    for file in web.glob(f"*.{extension}"):
        resources[file.name] = file
for folder in ("agents", "phosphor"):
    for file in (root / "assets/icons" / folder).glob("*.svg"):
        if file.name in resources:
            raise SystemExit(f"Duplicate terminal asset: {file.name}")
        resources[file.name] = file
for name, source in resources.items():
    shutil.copyfile(source, destination / name)
