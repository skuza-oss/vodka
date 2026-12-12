"""Reproduce the checked-in overlay glyph subset (requires Pillow 13.0.0).

Pass the upstream NotoSansCJKsc-Regular.otf file. No downloads occur during
normal Cargo builds. Font source and license are documented in overlay/locales.
"""
import argparse
import hashlib
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("font", type=Path)
args = parser.parse_args()
expected = "2c76254f6fc379fddfce0a7e84fb5385bb135d3e399294f6eeb6680d0365b74b"
assert hashlib.sha256(args.font.read_bytes()).hexdigest() == expected, "unexpected font source"
root = Path(__file__).resolve().parents[1]
overlay = root / "crates/larp-gpu/src/overlay"
chars = sorted({c for c in (overlay / "locales/zh-CN.tsv").read_text(encoding="utf-8") if not c.isascii()})
assert all(ord(c) <= 0xFFFF for c in chars), "atlas uses BMP scalar keys"
font = ImageFont.truetype(str(args.font), 17)
data = bytearray()
for c in chars:
    image = Image.new("L", (22, 18))
    ImageDraw.Draw(image).text((2, 0), c, font=font, fill=255, anchor="lt")
    data.extend(ord(c).to_bytes(2, "little"))
    for y in range(18):
        bits = sum(1 << x for x in range(22) if image.getpixel((x, y)) >= 80)
        data.extend(bits.to_bytes(3, "little"))
(overlay / "zh-font.bin").write_bytes(data)
print(f"Wrote {len(chars)} glyphs ({len(data)} bytes)")
