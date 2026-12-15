"""Draw the homepage's globe icon (packages/render_lab/assets/icons/globe.png).

A white globe on a transparent background: its outline, the equator, two
parallels, the central meridian, and one pair of meridians as an ellipse.
Every pixel averages 4x4 samples, so the strokes are antialiased; the
homepage tints and scales it. Written as a white mask (tools/icons/mask.py).

    python3 tools/icons/globe.py [output.png]
"""

import math
import sys
from pathlib import Path

# A sibling import when run as a script; relative when run as a module (python3 -m tools.icons.globe).
if __package__:
    from .mask import write
else:
    from mask import write

SIZE = 64
RADIUS = 28.0
STROKE = 3.6


def covered(x: float, y: float) -> bool:
    """Whether the point (relative to the centre, in pixels) is on a stroke."""
    half = STROKE / 2.0
    r = math.hypot(x, y)
    if abs(r - RADIUS) <= half:
        # On the outline.
        return True
    if r > RADIUS:
        # Outside the globe, nothing is drawn.
        return False
    # The equator, two parallels, and the central meridian.
    if any(abs(y - level) <= half for level in (0.0, -RADIUS * 0.5, RADIUS * 0.5)) or abs(x) <= half:
        return True
    # Two meridians, as an ellipse: its implicit function over its gradient's length.
    a = RADIUS * 0.5
    f = (x / a) ** 2 + (y / RADIUS) ** 2 - 1.0
    gradient = math.hypot(2.0 * x / a**2, 2.0 * y / RADIUS**2)
    return gradient > 0.0 and abs(f) / gradient <= half


def main(argv: list[str]) -> None:
    root = Path(__file__).resolve().parents[2]
    out = Path(argv[1]) if len(argv) > 1 else root / "packages/render_lab/assets/icons/globe.png"
    centre = SIZE / 2.0
    write(out, SIZE, lambda x, y: covered(x - centre, y - centre))


if __name__ == "__main__":
    main(sys.argv)
