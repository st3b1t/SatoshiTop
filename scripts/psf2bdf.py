"""Converts a PSF1 console font with a Unicode table into a BDF font encoded
in ISO10646-1, so xterm draws exactly the glyphs of the Linux console font:
one BDF glyph per Unicode code point the console maps to each PSF glyph."""

import sys

psf_path, bdf_path, name = sys.argv[1], sys.argv[2], sys.argv[3]
data = open(psf_path, "rb").read()
assert data[0:2] == b"\x36\x04", "not a PSF1 font"
mode, height = data[2], data[3]
count = 512 if mode & 0x01 else 256
assert mode & 0x02, "no Unicode table"
glyphs = [data[4 + i * height : 4 + (i + 1) * height] for i in range(count)]

# Unicode table: per glyph, uint16 code points up to 0xFFFF; after 0xFFFE come
# sequences, which a single cell cannot show and are skipped.
table = data[4 + count * height :]
pos, codes = 0, {}
for glyph in range(count):
    in_sequence = False
    while True:
        value = table[pos] | table[pos + 1] << 8
        pos += 2
        if value == 0xFFFF:
            break
        if value == 0xFFFE:
            in_sequence = True
        elif not in_sequence:
            codes.setdefault(value, glyph)

width = 8
out = [
    "STARTFONT 2.1",
    f"FONT -misc-{name}-medium-r-normal--{height}-{height * 10}-75-75-c-{width * 10}-iso10646-1",
    f"SIZE {height} 75 75",
    f"FONTBOUNDINGBOX {width} {height} 0 -4",
    "STARTPROPERTIES 4",
    f"FONT_ASCENT {height - 4}",
    "FONT_DESCENT 4",
    "DEFAULT_CHAR 32",
    "SPACING \"C\"",
    "ENDPROPERTIES",
    f"CHARS {len(codes)}",
]
for code, glyph in sorted(codes.items()):
    out += [
        f"STARTCHAR U+{code:04X}",
        f"ENCODING {code}",
        f"SWIDTH 500 0",
        f"DWIDTH {width} 0",
        f"BBX {width} {height} 0 -4",
        "BITMAP",
    ]
    out += [f"{row:02X}" for row in glyphs[glyph]]
    out.append("ENDCHAR")
out.append("ENDFONT")
open(bdf_path, "w").write("\n".join(out) + "\n")
print(f"{len(codes)} code points from {count} glyphs")
