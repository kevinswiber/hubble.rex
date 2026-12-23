"""Generate the offline counter bundle from the same PNGs as the Rex probe."""
from pathlib import Path
import base64
import sys

root = Path(__file__).resolve().parent
sys.path.insert(0, str(root.parent))
from kitty_cadence import picture

frames = root / "Frames"
frames.mkdir(exist_ok=True)
for n in range(45):
    (frames / f"{n}.png").write_bytes(base64.b64decode(picture(n), validate=True))
