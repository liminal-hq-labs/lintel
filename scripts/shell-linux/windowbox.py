#!/usr/bin/env python3
# Prints the bounding box of the window in a screenshot of the private mutter: "x0 y0 x1 y1".
# The backdrop is a dark blue vignette with a red channel below 40, and every colour the probe draws has
# a red channel above 90, so the box is where red is above 70.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

import sys

import numpy as np
from PIL import Image

pixels = np.asarray(Image.open(sys.argv[1]).convert("RGB")).astype(int)
differs = pixels[:, :, 0] > 70
rows = np.where(differs.sum(axis=1) > 40)[0]
cols = np.where(differs.sum(axis=0) > 40)[0]
if len(rows) == 0 or len(cols) == 0:
	sys.exit("no window found")
print(cols[0], rows[0], cols[-1] + 1, rows[-1] + 1)
