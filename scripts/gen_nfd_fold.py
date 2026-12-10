"""Writes game/crates/api/src/services/nfd_fold.rs: the folding the UI kit's search makes of a text (NFD, combining
accents U+0300 to U+036F dropped), as a table the game's own search (modsHost.find) reads, so both find the same.
Run: python3 -I scripts/gen_nfd_fold.py > game/crates/api/src/services/nfd_fold.rs"""
import unicodedata, sys
rows=[]
for cp in range(0x80, 0x110000):
    if 0xAC00 <= cp <= 0xD7A3 or 0xD800 <= cp <= 0xDFFF: continue
    c=chr(cp)
    d=unicodedata.normalize("NFD", c)
    if d == c: continue
    out="".join(x for x in d if not (0x300 <= ord(x) <= 0x36f))
    if out == c: continue
    rows.append((cp, out))
print(f"// Generated from Python {sys.version.split()[0]}'s unicodedata (Unicode {unicodedata.unidata_version}): each character", file=sys.stdout)
print("// whose NFD differs, as the UI kit's `folded` makes it (NFD, then U+0300 to U+036F dropped); Hangul syllables are", )
print("// decomposed by their formula in `folded`. Do not edit: run the generator again (scripts/gen_nfd_fold.py).")
print(f"pub(super) static NFD_FOLD: [(u32, &str); {len(rows)}] = [")
for cp,out in rows:
    esc="".join(ch if 0x20<=ord(ch)<0x7f and ch not in '\\"' else "\\u{%x}"%ord(ch) for ch in out)
    print(f'    (0x{cp:x}, "{esc}"),')
print("];")
