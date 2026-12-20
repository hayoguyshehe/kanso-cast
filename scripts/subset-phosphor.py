#!/usr/bin/env python3
"""Subset Phosphor.ttf down to only the icon codepoints referenced in icons.rs.

When adding new Phosphor glyphs to crates/studio-gpui/src/icons.rs later, restore
the full upstream Phosphor.ttf from git history (e.g. `git show 74f1bd4:crates/studio-gpui/assets/Phosphor.ttf`)
before re-running this script with `--input` pointing at the full font.
"""

from __future__ import annotations

import argparse
import re
import tempfile
from pathlib import Path
from fontTools import subset as ft_subset
from fontTools.ttLib import TTFont

CODEPOINT_RE = re.compile(r'pub\s+const\s+[A-Z0-9_]+:\s*&str\s*=\s*"\\u\{([0-9A-Fa-f]+)\}"')


def parse_used_codepoints(icons_rs: Path) -> list[int]:
    text = icons_rs.read_text(encoding="utf-8")
    cps = sorted({int(m.group(1), 16) for m in CODEPOINT_RE.finditer(text)})
    if not cps:
        raise SystemExit(f"No \\u{{XXXX}} codepoints found in {icons_rs}")
    return cps


def subset_font(input_ttf: Path, output_ttf: Path, icons_rs: Path) -> tuple[int, int, int]:
    cps = parse_used_codepoints(icons_rs)
    orig_bytes = input_ttf.stat().st_size

    # Always include ASCII space + replacement char fallback alongside the Phosphor PUA icons.
    unicodes_arg = ",".join([f"U+{cp:04X}" for cp in cps])

    output_ttf.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp_dir:
        tmp_out = Path(tmp_dir) / "Phosphor.subset.ttf"
        ft_subset.main([
            str(input_ttf),
            f"--unicodes={unicodes_arg}",
            f"--output-file={tmp_out}",
            "--name-IDs=*",
            "--name-legacy",
            "--layout-features=*",
            "--no-hinting",
            "--desubroutinize",
        ])

        # Verify every codepoint & family name before replacing target file.
        font = TTFont(tmp_out)
        cmap = font.getBestCmap() or {}
        missing = [f"U+{cp:04X}" for cp in cps if cp not in cmap]
        if missing:
            raise RuntimeError(f"Subsetted font is missing {len(missing)} codepoints: {missing}")

        names = [
            rec.toUnicode()
            for rec in font["name"].names
            if rec.nameID in (1, 4, 16)
        ]
        if not any("phosphor" in n.lower() for n in names):
            raise RuntimeError(f"Subsetted font lost Phosphor family name: {names}")

        new_bytes = tmp_out.stat().st_size
        output_ttf.write_bytes(tmp_out.read_bytes())

    return len(cps), orig_bytes, new_bytes


def main() -> None:
    repo_root = Path(__file__).resolve().parent.parent
    default_font = repo_root / "crates" / "studio-gpui" / "assets" / "Phosphor.ttf"
    default_icons = repo_root / "crates" / "studio-gpui" / "src" / "icons.rs"

    parser = argparse.ArgumentParser(description="Subset Phosphor.ttf to glyphs used in icons.rs")
    parser.add_argument("--input", type=Path, default=default_font)
    parser.add_argument("--output", type=Path, default=default_font)
    parser.add_argument("--icons", type=Path, default=default_icons)
    args = parser.parse_args()

    count, before, after = subset_font(args.input, args.output, args.icons)
    saved_pct = (1.0 - (after / before)) * 100.0 if before else 0.0
    print(
        f"Subsetted {count} icons in {args.output}: "
        f"{before / 1024:.1f} KB -> {after / 1024:.1f} KB (-{saved_pct:.1f}%)"
    )


if __name__ == "__main__":
    main()
