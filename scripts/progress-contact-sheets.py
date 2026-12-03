#!/usr/bin/env python3
# Builds the contact sheets of the progress, log view and toast goldens, for the evidence folder.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Usage: progress-contact-sheets.py <golden folder> <output folder>

Reads tests/golden/progress/*.2x.png and writes one sheet per group, a caption under each frame.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SHEET_GROUPS = {
	"progress-bars": [
		"bar-determinate",
		"bar-indeterminate-start",
		"bar-indeterminate-middle",
		"bar-indeterminate-end",
		"steps",
	],
	"log-view": [
		"log-tail",
		"log-short",
		"log-paused",
		"log-selected",
		"log-wide",
		"log-ar-xb",
	],
	"toasts": [
		"toast-info",
		"toast-success",
		"toast-warning",
		"toast-error",
		"toast-focus-dismiss",
	],
	"toast-stacks": [
		"toasts-afterglow",
		"toasts-light",
		"toasts-dark",
		"toasts-ar-xb",
	],
	"sheets": [
		"sheet-afterglow",
		"sheet-light",
		"sheet-dark",
		"sheet-ar-xb",
	],
}
COLUMNS = {"progress-bars": 2, "log-view": 2, "toasts": 2, "toast-stacks": 2, "sheets": 4}
GROUND = (40, 40, 44)
CAPTION_COLOUR = (230, 230, 230)
GAP = 16


def caption_font(size):
	for path in (
		"/usr/share/fonts/TTF/DejaVuSans.ttf",
		"/usr/share/fonts/dejavu/DejaVuSans.ttf",
	):
		if Path(path).exists():
			return ImageFont.truetype(path, size)
	return ImageFont.load_default()


def build_sheet(names, golden_folder, columns):
	frames = []
	for name in names:
		path = golden_folder / f"{name}.2x.png"
		if path.exists():
			frames.append((name, Image.open(path).convert("RGBA")))
	if not frames:
		return None
	cell_width = max(frame.width for _, frame in frames)
	cell_height = max(frame.height for _, frame in frames) + 28
	rows = (len(frames) + columns - 1) // columns
	sheet = Image.new(
		"RGB",
		(columns * (cell_width + GAP) + GAP, rows * (cell_height + GAP) + GAP),
		GROUND,
	)
	draw = ImageDraw.Draw(sheet)
	label_font = caption_font(18)
	for index, (name, frame) in enumerate(frames):
		left = GAP + (index % columns) * (cell_width + GAP)
		top = GAP + (index // columns) * (cell_height + GAP)
		sheet.paste(frame, (left, top), frame)
		draw.text((left, top + frame.height + 4), name, fill=CAPTION_COLOUR, font=label_font)
	return sheet


def main():
	golden_folder, output_folder = Path(sys.argv[1]), Path(sys.argv[2])
	output_folder.mkdir(parents=True, exist_ok=True)
	for group, names in SHEET_GROUPS.items():
		sheet = build_sheet(names, golden_folder, COLUMNS[group])
		if sheet:
			sheet.save(output_folder / f"{group}.png")


main()
