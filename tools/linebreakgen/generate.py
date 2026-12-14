#!/usr/bin/env python3
"""Generate the UAX #14 line break table (packages/gpx/linebreak_data.calx) and the conformance test data
(tests/fixtures/unicode/LineBreakTest.txt) from the Unicode Character Database.

Usage: generate.py <ucd-dir>, where <ucd-dir> holds these Unicode 17.0.0 files (https://www.unicode.org/Public/17.0.0/ucd/):
LineBreak.txt, EastAsianWidth.txt, DerivedGeneralCategory.txt, emoji-data.txt and LineBreakTest.txt.
The data is under the Unicode License v3 (tools/linebreakgen/LICENSE.unicode).
"""

from itertools import groupby
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
VERSION = "17.0.0"

CLASSES = [
    "BK", "CR", "LF", "NL", "SP", "ZW", "ZWJ", "CM", "WJ", "GL", "BA", "HY", "HH", "BB", "B2", "CB", "OP", "CL", "CP",
    "EX", "IS", "SY", "NS", "QU", "IN", "NU", "PR", "PO", "AL", "HL", "ID", "EB", "EM", "JL", "JV", "JT", "H2", "H3", "RI",
    "AK", "AP", "AS", "VF", "VI", "QU_Pi", "QU_Pf",
]
EAST_ASIAN, PICTOGRAPHIC = 0x40, 0x80
MAX = 0x110000
DENSE_END = 0x20000
SHIFT = 5
BLOCK = 1 << SHIFT


def ranges(path, missing=False):
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        if missing:
            if not line.startswith("# @missing:"):
                continue
            line = line[len("# @missing:"):]
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        cps, value = [f.strip() for f in line.split(";")[:2]]
        first, _, last = cps.partition("..")
        yield int(first, 16), int(last or first, 16), value


def fill(table, first, last, value):
    table[first : last + 1] = [value] * (last + 1 - first)


def load(ucd):
    def prop(name, default):
        table = [default] * MAX
        for missing in (True, False):
            for first, last, value in ranges(ucd / name, missing):
                fill(table, first, last, value)
        return table

    lb = prop("LineBreak.txt", "XX")
    ea = prop("EastAsianWidth.txt", "N")
    gc = prop("DerivedGeneralCategory.txt", "Cn")
    xp = [False] * MAX
    for first, last, value in ranges(ucd / "emoji-data.txt"):
        if value == "Extended_Pictographic":
            fill(xp, first, last, True)

    values = bytearray(MAX)
    for cp in range(MAX):
        c = lb[cp]
        if c in ("AI", "SG", "XX"):
            c = "AL"
        elif c == "SA":
            c = "CM" if gc[cp] in ("Mn", "Mc") else "AL"
        elif c == "CJ":
            c = "NS"
        elif c == "QU" and gc[cp] in ("Pi", "Pf"):
            c = "QU_" + gc[cp]
        values[cp] = (
            CLASSES.index(c)
            | (EAST_ASIAN if ea[cp] in ("F", "W", "H") else 0)
            | (PICTOGRAPHIC if xp[cp] and gc[cp] == "Cn" else 0)
        )
    return values


def table(values):
    blocks, index = bytearray(values[:256]), list(range(0, 256, BLOCK))
    for start in range(256, DENSE_END, BLOCK):
        block = values[start : start + BLOCK]
        offset = blocks.find(block)
        if offset < 0:
            overlap = BLOCK - 1
            while overlap and not blocks.endswith(block[:overlap]):
                overlap -= 1
            offset = len(blocks) - overlap
            blocks.extend(block[overlap:])
        index.append(offset)
    assert max(index) < 65536
    return index, blocks


def sparse_branches(values):
    start = DENSE_END
    out = []
    for value, group in groupby(values[DENSE_END:]):
        end = start + sum(1 for _ in group)
        if value != CLASSES.index("AL"):
            out.append(f"    if cp >= 0x{start:X}u32 and cp < 0x{end:X}u32 {{\n        return {value}u8\n    }}")
        start = end
    return "\n".join(out)


def calx_rows(numbers, suffix, per_line):
    lines = []
    for i in range(0, len(numbers), per_line):
        chunk = ", ".join(f"{n}{suffix}" for n in numbers[i : i + per_line])
        lines.append(f"    {chunk},")
    return "\n".join(lines)


def emit_calx(values, index, blocks):
    enum_variants = "\n".join(f"    {name} = {i}u8" for i, name in enumerate(CLASSES[:-2]))
    branches = sparse_branches(values)
    idx_rows = calx_rows(index, "u16", 20)
    blk_rows = calx_rows(list(blocks), "u8", 32)
    return (
        f"// Generated from Unicode Character Database {VERSION} via tools/linebreakgen/generate.py.\n"
        f"// Unicode data: Copyright (c) 1991-2025 Unicode, Inc. Distributed under the Unicode License v3.\n"
        f"// See tools/linebreakgen/LICENSE.unicode.\n\n"
        f'pub const UNICODE_VERSION: str = "{VERSION}"\n'
        f"pub const QU_PI: u8 = {len(CLASSES) - 2}u8\n"
        f"pub const QU_PF: u8 = {len(CLASSES) - 1}u8\n"
        f"pub const EAST_ASIAN_BIT: u8 = 0x{EAST_ASIAN:02X}u8\n"
        f"pub const PICTOGRAPHIC_BIT: u8 = 0x{PICTOGRAPHIC:02X}u8\n"
        f"pub const DENSE_END: u32 = 0x{DENSE_END:X}u32\n"
        f"pub const BLOCK_SHIFT: u32 = {SHIFT}u32\n"
        f"pub const BLOCK_MASK: u32 = {BLOCK - 1}u32\n\n"
        f"pub enum LineBreakClass: u8 {{\n{enum_variants}\n}}\n\n"
        f"pub fn sparse_value(cp: u32) -> u8 {{\n{branches}\n    return u8(LineBreakClass.AL)\n}}\n\n"
        f"pub const LB_INDEX: [u16; {len(index)}] = [\n{idx_rows}\n]\n\n"
        f"pub const LB_BLOCKS: [u8; {len(blocks)}] = [\n{blk_rows}\n]\n"
    )


def test_data(ucd):
    lines = (ucd / "LineBreakTest.txt").read_text(encoding="utf-8").splitlines()
    header = []
    for line in lines:
        if not line.startswith("#"):
            break
        header.append(line)
    cases = [re.sub(r"\s*#.*$", "", line) for line in lines if line and not line.startswith("#")]
    note = [f"# The test lines of LineBreakTest-{VERSION}.txt without their comments (tools/linebreakgen/generate.py)."]
    return "\n".join(header[:5] + note + cases) + "\n"


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    ucd = Path(sys.argv[1])
    values = load(ucd)
    index, blocks = table(values)
    (ROOT / "packages/gpx/linebreak_data.calx").write_text(
        emit_calx(values, index, blocks), encoding="utf-8", newline="\n"
    )
    out = ROOT / "tests/fixtures/unicode/LineBreakTest.txt"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(test_data(ucd), encoding="utf-8", newline="\n")
    print(f"{len(index)} offsets, {2 * len(index) + len(blocks)} bytes")


if __name__ == "__main__":
    main()
