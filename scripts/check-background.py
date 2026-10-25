#!/usr/bin/env python3
"""Compare Herdr popup frame and every interior cell from tmux capture-pane -e -p.

Capture the initial form with no menu open and prompt focus. --exclude x,y,w,h
can explicitly exempt intentional menu/button/selection rectangles (0-based,
absolute terminal cells). No colors are automatically exempted.
"""
import argparse
from dataclasses import dataclass
from pathlib import Path
import re
import unicodedata


@dataclass
class Cell:
    char: str
    background: object


def cells(text):
    fg, bg, reverse = "default-fg", "default-bg", False
    lines = []
    for line in text.splitlines():
        row = []
        for token in re.findall(r"\x1b\[[0-9;:]*m|[^\x1b]", line):
            if token.startswith("\x1b["):
                codes = [int(v or 0) for v in token[2:-1].replace(":", ";").split(";")]
                i = 0
                while i < len(codes):
                    code = codes[i]
                    if code == 0:
                        fg, bg, reverse = "default-fg", "default-bg", False
                    elif code == 7:
                        reverse = True
                    elif code == 27:
                        reverse = False
                    elif code == 39:
                        fg = "default-fg"
                    elif code == 49:
                        bg = "default-bg"
                    elif 30 <= code <= 37 or 90 <= code <= 97:
                        fg = f"index:{code - (30 if code < 90 else 82)}"
                    elif 40 <= code <= 47 or 100 <= code <= 107:
                        bg = f"index:{code - (40 if code < 100 else 92)}"
                    elif code in (38, 48):
                        mode = codes[i + 1]
                        if mode == 2:
                            color = "#%02x%02x%02x" % tuple(codes[i + 2:i + 5])
                            i += 4
                        elif mode == 5:
                            color = f"index:{codes[i + 2]}"
                            i += 2
                        else:
                            raise ValueError(f"Unsupported SGR color: {codes}")
                        if code == 38:
                            fg = color
                        else:
                            bg = color
                    i += 1
            else:
                if unicodedata.combining(token):
                    continue
                width = 2 if unicodedata.east_asian_width(token) in "WF" else 1
                row.append(Cell(token, fg if reverse else bg))
                if width == 2:
                    row.append(Cell("", fg if reverse else bg))
        lines.append(row)
    return lines


def popup_rect(lines):
    # The outer Herdr frame encloses Quick Launch; the Prompt block does not.
    for y, row in enumerate(lines):
        for x, cell in enumerate(row):
            if cell.char != "┌":
                continue
            right = next((i for i in range(x + 1, len(row)) if row[i].char == "┐"), None)
            if right is None:
                continue
            for bottom in range(y + 1, len(lines)):
                r = lines[bottom]
                if len(r) > right and r[x].char == "└" and r[right].char == "┘":
                    inside = "\n".join("".join(c.char for c in r[x + 1:right]) for r in lines[y + 1:bottom])
                    if "Quick Launch" in inside:
                        return x, y, right, bottom
                    break
    raise ValueError("No Herdr frame enclosing Quick Launch found")


def check(text, excludes=()):
    lines = cells(text)
    x, y, right, bottom = popup_rect(lines)
    background = lines[y][x].background
    frame = [(cx, cy) for cy in range(y, bottom + 1) for cx in range(x, right + 1)
             if cy in (y, bottom) or cx in (x, right)]
    interior = [(cx, cy) for cy in range(y + 1, bottom) for cx in range(x + 1, right)
                if not any(ex <= cx < ex + ew and ey <= cy < ey + eh for ex, ey, ew, eh in excludes)]
    if not interior:
        raise ValueError("No interior cells remain to check")
    mismatches = [(cx, cy, lines[cy][cx].background if cx < len(lines[cy]) else "missing") for cx, cy in frame + interior
                  if cx >= len(lines[cy]) or lines[cy][cx].background != background]
    if mismatches:
        raise ValueError(f"Background mismatch: frame={background}, {len(mismatches)} cells; first={mismatches[:8]}")
    return f"PASS frame={background}, {len(frame)} border + {len(interior)} interior cells, rect=({x},{y})..({right},{bottom})"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("--exclude", action="append", default=[], type=lambda s: tuple(map(int, s.split(","))))
    args = parser.parse_args()
    if any(len(r) != 4 or r[2] <= 0 or r[3] <= 0 for r in args.exclude):
        parser.error("--exclude expects x,y,width,height with positive dimensions")
    try:
        print(check(args.capture.read_text(), args.exclude))
    except (ValueError, IndexError, OSError) as error:
        parser.exit(1, f"FAIL {error}\n")


if __name__ == "__main__":
    main()
