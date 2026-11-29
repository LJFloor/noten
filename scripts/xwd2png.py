"""Converts a 24/32-bit TrueColor XWD (as xwd writes from Xvfb) to PNG. usage: xwd2png.py in.xwd out.png"""
import struct
import sys

from PIL import Image

data = open(sys.argv[1], "rb").read()
fields = struct.unpack(">25I", data[:100])
header_size, _version, _fmt, depth, width, height = fields[:6]
byte_order = fields[7]
bits_per_pixel = fields[11]
bytes_per_line = fields[12]
ncolors = fields[19]
offset = header_size + ncolors * 12
bpp = bits_per_pixel; assert bpp in (24, 32), f"bpp {bpp} {fields}"
raw = data[offset : offset + bytes_per_line * height]
mode = ("BGRX" if byte_order == 0 else "XRGB") if bpp == 32 else ("BGR" if byte_order == 0 else "RGB")
img = Image.frombuffer("RGB", (width, height), raw, "raw", mode, bytes_per_line, 1)
img.save(sys.argv[2])
print(f"{sys.argv[2]}: {width}x{height}")
