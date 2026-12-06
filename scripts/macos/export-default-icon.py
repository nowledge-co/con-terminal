"""Export portable launcher art from the checked-in Icon Composer document."""
from hashlib import sha256
from pathlib import Path
import re
import subprocess
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "mobile/ios/App/TerminalIcon.icon"
DEVELOPER = Path(subprocess.check_output(["xcode-select", "-p"], text=True).strip())
TOOL = DEVELOPER.parent / "Applications/Icon Composer.app/Contents/Executables/ictool"
DESKTOP = ROOT / "assets/app-icons/con-raccoon-tail-A6.png"
ANDROID = ROOT / "mobile/android/app/src/main/res"


def export():
    with tempfile.TemporaryDirectory() as folder:
        png = Path(folder) / "export.png"
        subprocess.run([TOOL, SOURCE, "--export-image", "--output-file", png,
                        "--platform", "macOS", "--rendition", "Default",
                        "--width", "1024", "--height", "1024", "--scale", "1"], check=True)
        artwork = Image.open(png).convert("RGBA")
    # Desktop launchers provide their own spacing. Match the macOS optical grid.
    desktop = Image.new("RGBA", (512, 512))
    desktop.alpha_composite(artwork.resize((412, 412), Image.Resampling.LANCZOS), (50, 50))
    desktop.save(DESKTOP, optimize=True)
    desktop.resize((256, 256), Image.Resampling.LANCZOS).save(
        ROOT / "packaging/flatpak/con-raccoon-tail-A6.png", optimize=True)
    manifest = ROOT / "packaging/flatpak/aetherpak.yaml"
    manifest.write_text(re.sub(r"source-sha256: [0-9a-f]{64}",
                               "source-sha256: " + sha256(DESKTOP.read_bytes()).hexdigest(),
                               manifest.read_text()))
    for size in (192, 512):
        artwork.resize((size, size), Image.Resampling.LANCZOS).save(
            ROOT / f"crates/con-remote/web/icon-{size}.png", optimize=True)
    # Adaptive launcher masks show roughly the central 72 of 108 dp. Extend
    # the cropped fur to the bleed edges so parallax never reveals a hard cut.
    face = Image.open(SOURCE / "Assets/Raccoon.png").convert("RGBA").resize(
        (288, 288), Image.Resampling.LANCZOS)
    layer = Image.new("RGBA", (432, 432))
    layer.paste(face, (72, 72))
    layer.paste(face.crop((287, 0, 288, 288)).resize((72, 288)), (360, 72))
    layer.paste(layer.crop((0, 359, 432, 360)).resize((432, 72)), (0, 360))
    layer.save(ANDROID / "drawable-nodpi/con_foreground.png", optimize=True)


if __name__ == "__main__":
    export()
