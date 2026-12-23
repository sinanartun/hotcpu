"""Writes the app's icons from Images/source/AppIcon.png. Needs Pillow: python create_icons.py

Makes Images/AppIcon.ico (exe files, title bars, benchmark window) and the
Square44x44Logo files of the package (taskbar, Start menu list).

The source picture is the pepper of the splash animation (Images/source/HotCPU.blend,
frame 26) without the texts and sparks, turned 12 degrees so that it fills a square
better, and with a stem twice as bright so that it shows on a dark taskbar.
"""
import io
import re
import struct
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).parent
SOURCE = Image.open(ROOT / "Images/source/AppIcon.png").convert("RGBA")
ICO_SIZES = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256]


def render(size, margin=0.0):
    inner = round(size * (1 - 2 * margin))
    icon = Image.new("RGBA", (size, size))
    offset = (size - inner) // 2
    icon.paste(SOURCE.resize((inner, inner), Image.LANCZOS), (offset, offset))
    return icon


def ico_image(size):
    """One picture of the .ico: PNG for 256 px, the older bitmap format below that."""
    out = io.BytesIO()
    if size == 256:
        render(size).save(out, "PNG", optimize=True)
        return out.getvalue()
    render(size).save(out, "ICO", sizes=[(size, size)], bitmap_format="bmp")
    data = out.getvalue()
    length, offset = struct.unpack_from("<II", data, 14)
    return data[offset:offset + length]


def write_ico(path):
    images = [ico_image(size) for size in ICO_SIZES]
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = len(header) + 16 * len(images)
    body = b""
    for size, data in zip(ICO_SIZES, images):
        header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset + len(body))
        body += data
    path.write_bytes(header + body)


write_ico(ROOT / "Images/AppIcon.ico")
for path in (ROOT / "HotCPU.Package/Images").glob("Square44x44Logo.*.png"):
    target = re.search(r"targetsize-(\d+)", path.name)
    if target:
        icon = render(int(target[1]))
    else:
        scale = int(re.search(r"scale-(\d+)", path.name)[1])
        icon = render(44 * scale // 100, margin=0.08)
    icon.save(path, optimize=True)
