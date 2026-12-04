#!/usr/bin/env python3
# Prints the bounding box of the window in a screenshot of the private mutter: "x0 y0 x1 y1".
# With a second argument, a screenshot of the same screen with no window, the box is where the pixel has
# lost the backdrop's blue cast: the backdrop's blue minus red is large, a shadow over it only dims
# that (it stays above about .4 of it), and the probe's ground and chrome (near black, or light) have
# almost none. Without one, the backdrop is a blue vignette whose red channel is below 40 and the box
# is where red is above 70.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

import sys

import numpy as np
from PIL import Image

pixels = np.asarray(Image.open(sys.argv[1]).convert("RGB")).astype(int)
if len(sys.argv) > 2:
	reference = np.asarray(Image.open(sys.argv[2]).convert("RGB")).astype(int)
	cast = lambda image: image[:, :, 2] - image[:, :, 0]
	differs = cast(pixels) < 0.25 * cast(reference)
else:
	differs = pixels[:, :, 0] > 70
rows = np.where(differs.sum(axis=1) > 40)[0]
cols = np.where(differs.sum(axis=0) > 40)[0]
if len(rows) == 0 or len(cols) == 0:
	sys.exit("no window found")
print(cols[0], rows[0], cols[-1] + 1, rows[-1] + 1)
