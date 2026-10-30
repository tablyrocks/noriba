"""Add the #158 status colors to the 24 per-theme swatch SVGs of the theme guide.

The SVGs were generated for #110 and the generator is not in the tree, so this script edits them
in place, once per file (a marker comment makes a second run a no-op). For each
`docs/guide/{en,ja}/themes/gui-<concept>-<mode>.svg` it

* replaces the waiting row's amber left bar with the waiting dot and moves the row text over,
* paints the running tile dot, the diagnostics dot and the three header dots with the theme's own
  status colors (the header dots use the `_on_header` variants), and
* appends swatches for `status_running`, `status_success` and `status_failed`, then one swatch for
  every `*_on_header` variant that differs from its panel value, labelled "<token> (on header)".

Input: `status_colors.json` next to this script, `{ "<concept>-<mode>": { "<token>": "#RRGGBB" } }`
(dumped from `Palette::for_theme`). The en and ja SVGs are identical, so both sets get the same
bytes. Run with `python -I docs/guide/tools/patch_status_swatches.py` from the repository root.

This was a one-time migration of the #110 SVGs. Do not re-run it on regenerated SVGs: it expects
the #110 layout (the amber left bar, fixed swatch columns) and would misplace the dots elsewhere.

When a theme's status colors change, regenerate `status_colors.json` from `Palette::for_theme`
(the `noriba-gallery` test `guide_status_colors_match_the_palette_for_every_theme` fails until
it matches) and update the swatch colors in the SVGs to the new values.
"""

import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[3]
DATA = pathlib.Path(__file__).resolve().parent / "status_colors.json"
MARKER = "<!-- status-swatches -->"
BASE = ["status_running", "status_success", "status_failed"]
ON_HEADER = [
    "status_running_on_header",
    "status_success_on_header",
    "status_failed_on_header",
    "attention_on_header",
]
COLUMNS = [476, 634, 792]
FONT = "Segoe UI, -apple-system, sans-serif"
MONO = "Consolas, monospace"


def lum(hex_color):
    def chan(v):
        v /= 255
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4

    r, g, b = (int(hex_color[i : i + 2], 16) for i in (1, 3, 5))
    return 0.2126 * chan(r) + 0.7152 * chan(g) + 0.0722 * chan(b)


def ink(fill):
    """The swatch text color of the generator: whichever of the two inks reads better."""
    dark, light = "#111418", "#F8FAFC"
    f = lum(fill) + 0.05
    on_dark = f / (lum(dark) + 0.05)
    on_light = (lum(light) + 0.05) / f
    return dark if on_dark >= on_light else light


def swatch(x, y, token, label, fill, small):
    text = ink(fill)
    size = "9.5" if small else "10.5"
    return (
        f'  <g transform="translate({x}, {y})">\n'
        f'    <rect x="0" y="0" width="150" height="40" rx="7" fill="{fill}" stroke="#888888" '
        f'stroke-opacity="0.35" stroke-width="1"/>\n'
        f'    <text x="8" y="16" font-family="{FONT}" font-size="{size}" font-weight="600" '
        f'fill="{text}">{label}</text>\n'
        f'    <text x="8" y="32" font-family="{MONO}" font-size="11" fill="{text}" '
        f'fill-opacity="0.9">{fill}</text>\n'
        f"  </g>"
    )


def patch(svg, colors):
    if MARKER in svg:
        return svg
    attention = colors["attention"]
    # 1) The waiting row: the amber bar becomes the waiting dot, the text moves right.
    bar = re.compile(
        r'(<g transform="translate\(56, 128\)">\n\s*<rect [^\n]*/>\n)'
        r'\s*<rect x="5" y="6" width="3" height="20" rx="1.5" fill="#[0-9A-Fa-f]{6}"/>\n'
        r"((?:\s*<text [^\n]*\n){3})"
    )
    m = bar.search(svg)
    assert m, "waiting row not found"
    texts = m.group(2)
    texts = re.sub(r'(<text x=")14(")', r"\g<1>26\2", texts, count=1)
    texts = re.sub(r'(<text x=")70(")', r"\g<1>82\2", texts, count=1)
    dot = f'        <circle cx="16" cy="16" r="4" fill="{attention}"/>\n'
    svg = svg[: m.start()] + m.group(1) + dot + texts + svg[m.end() :]
    # 2) The running tile dot and the diagnostics dot.
    svg, n = re.subn(
        r'(<circle cx="38" cy="78" r="4" fill=")#3B82F6(")',
        rf"\g<1>{colors['status_running']}\2",
        svg,
    )
    assert n == 1, "running tile dot not found"
    svg, n = re.subn(
        r'(<circle cx="14" cy="31" r="4" fill=")#22C55E(")',
        rf"\g<1>{colors['status_success']}\2",
        svg,
    )
    assert n == 1, "diagnostics dot not found"
    # 3) The three header dots, on the always-dark header.
    for cx, old, token in (
        (122, "#3B82F6", "status_running_on_header"),
        (134, "#22C55E", "status_success_on_header"),
        (146, "#EF4444", "status_failed_on_header"),
    ):
        svg, n = re.subn(
            rf'(<circle cx="{cx}" cy="12" r="4" fill=")' + old + '(")',
            rf"\g<1>{colors[token]}\2",
            svg,
        )
        assert n == 1, f"header dot {cx} not found"
    # 4) The swatches.
    items = [(t, t, colors[t], False) for t in BASE]
    for t in ON_HEADER:
        panel = t.replace("_on_header", "")
        if colors[t] != colors[panel]:
            items.append((t, f"{panel} (on header)", colors[t], True))
    cells = []
    for i, (token, label, fill, small) in enumerate(items):
        x = COLUMNS[i % 3]
        y = 412 + 46 * (i // 3)
        cells.append(swatch(x, y, token, label, fill, small))
    rows = (len(items) + 2) // 3
    height = 430 + 46 * rows
    svg = svg.replace('viewBox="0 0 960 430"', f'viewBox="0 0 960 {height}"', 1)
    svg = svg.replace(
        '<rect x="0" y="0" width="960" height="430" rx="12"',
        f'<rect x="0" y="0" width="960" height="{height}" rx="12"',
        1,
    )
    svg = svg.replace(
        'width="446" height="374" rx="12"', f'width="446" height="{height - 56}" rx="12"', 1
    )
    tail = "\n</svg>"
    assert svg.rstrip().endswith("</svg>")
    body = svg.rstrip()[: -len("</svg>")].rstrip("\n")
    return body + "\n  " + MARKER + "\n" + "\n".join(cells) + tail


def main():
    data = json.loads(DATA.read_text(encoding="utf-8"))
    for lang in ("en", "ja"):
        for theme, colors in data.items():
            path = ROOT / "docs" / "guide" / lang / "themes" / f"gui-{theme}.svg"
            raw = path.read_text(encoding="utf-8-sig")
            out = patch(raw, colors)
            if out != raw:
                path.write_text("﻿" + out, encoding="utf-8", newline="\n")
    print("ok", len(data) * 2, "files", file=sys.stderr)


if __name__ == "__main__":
    main()
