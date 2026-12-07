"""Fsm Sans: a face of Liberation Sans trimmed to Latin, Greek and Cyrillic characters, without hinting, renamed (see README.md).

Usage: python3 subset.py <LiberationSans-Style.ttf> <FsmSans-Style.ttf> <Regular|Bold|Italic>
"""
import sys
from fontTools import subset
from fontTools.ttLib import TTFont
src, dst, style = sys.argv[1], sys.argv[2], sys.argv[3]
opts = subset.Options()
opts.hinting = False
opts.layout_features = ['kern', 'liga']
opts.name_IDs = ['*']
opts.notdef_outline = True
font = TTFont(src)
unicodes = list(range(0x20, 0x7F)) + list(range(0xA0, 0x180)) + list(range(0x2010, 0x2028)) + list(range(0x2030, 0x203B)) + [0x20AC, 0x2122, 0x2190, 0x2191, 0x2192, 0x2193, 0x2212]
# Greek and Cyrillic: the characters of their basic blocks that the font has.
unicodes += [c for c in font.getBestCmap() if 0x370 <= c < 0x500]
sub = subset.Subsetter(opts)
sub.populate(unicodes=unicodes)
sub.subset(font)
family = 'Fsm Sans'
full = family if style == 'Regular' else f'{family} {style}'
ps = 'FsmSans-' + style.replace(' ', '')
name = font['name']
for rec in list(name.names):
    if rec.nameID in (1, 3, 4, 6, 7, 10, 16, 17, 21, 22):
        name.removeNames(nameID=rec.nameID)
for nid, value in [(1, family), (2, style), (3, f'{ps}; 1.0'), (4, full), (6, ps)]:
    name.setName(value, nid, 3, 1, 0x409)
    name.setName(value, nid, 1, 0, 0)
font.save(dst)
