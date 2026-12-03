#!/usr/bin/env python3
# Builds the contact sheets of the form-control goldens, for the evidence folder.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Usage: forms-contact-sheets.py <golden folder> <output folder>

Reads tests/golden/widgets/*.2x.png and writes one sheet per control, with a row per state and a
caption under each frame, plus a sheet of the text field's special cases and the three-theme
sheets side by side.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

STATES = ["rest", "hover", "focus", "pressed", "disabled", "invalid"]
CONTROLS = [
	"button-primary",
	"button-secondary",
	"button-danger",
	"button-ghost",
	"text-field",
	"checkbox",
	"radio",
	"switch",
	"dropdown",
]
EXTRAS = {
	"text-field-cases": [
		"text-field-filled",
		"text-field-selected",
		"text-field-partial",
		"text-field-long-end",
		"text-field-long-start",
		"text-field-composing",
		"text-field-ar",
		"text-field-ar-selected",
		"text-field-ar-empty",
		"text-field-ar-xb",
		"text-field-en-xa",
	],
	"toggled-and-open": [
		"checkbox-checked",
		"checkbox-mixed",
		"switch-on",
		"radio-chosen",
		"dropdown-open",
	],
	"themes": ["sheet-afterglow", "sheet-light", "sheet-dark", "sheet-ar-xb"],
}
GROUND = (40, 40, 44)
CAPTION = (230, 230, 230)
GAP = 16


def font(size):
	for path in (
		"/usr/share/fonts/TTF/DejaVuSans.ttf",
		"/usr/share/fonts/dejavu/DejaVuSans.ttf",
	):
		if Path(path).exists():
			return ImageFont.truetype(path, size)
	return ImageFont.load_default()


def sheet(names, golden, columns):
	frames = []
	for name in names:
		path = golden / f"{name}.2x.png"
		if path.exists():
			frames.append((name, Image.open(path).convert("RGBA")))
	if not frames:
		return None
	cell_w = max(frame.width for _, frame in frames)
	cell_h = max(frame.height for _, frame in frames) + 28
	rows = (len(frames) + columns - 1) // columns
	out = Image.new(
		"RGB",
		(columns * (cell_w + GAP) + GAP, rows * (cell_h + GAP) + GAP),
		GROUND,
	)
	draw = ImageDraw.Draw(out)
	label_font = font(18)
	for index, (name, frame) in enumerate(frames):
		x = GAP + (index % columns) * (cell_w + GAP)
		y = GAP + (index // columns) * (cell_h + GAP)
		out.paste(frame, (x, y), frame)
		draw.text((x, y + frame.height + 4), name, fill=CAPTION, font=label_font)
	return out


def main():
	golden, output = Path(sys.argv[1]), Path(sys.argv[2])
	output.mkdir(parents=True, exist_ok=True)
	for control in CONTROLS:
		image = sheet([f"{control}-{state}" for state in STATES], golden, 3)
		if image:
			image.save(output / f"{control}.png")
	for name, members in EXTRAS.items():
		columns = 4 if name == "themes" else 2
		image = sheet(members, golden, columns)
		if image:
			image.save(output / f"{name}.png")


main()
