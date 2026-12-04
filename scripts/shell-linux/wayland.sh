#!/usr/bin/env bash
# The Linux shell on Wayland, in a private headless mutter.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# The window's client-side shadow (UIK-196), drag, maximise, resize from inside and from the shadow,
# tiling and typing, with real pointer and key input and screenshots, on the GPU and then the CPU
# presenter. This is mutter in a headless session, not the owner's GNOME or KDE (see OWNER-CHECK.md).
# The clipboard against a second client is clipboard.sh.
# Usage: wayland.sh PATH_TO_PROBE_EXAMPLE SHOT_DIR

set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
probe=${1:?path to the probe example}
shots=${2:?screenshot directory}
mkdir -p "$shots"
export LINTEL_SHELL_RUN=${LINTEL_SHELL_RUN:-/tmp/lintel-shell-run}
started_session=no
if [ ! -f "$LINTEL_SHELL_RUN/env" ]; then
	bash "$here/session.sh" start || exit 1
	started_session=yes
fi
# shellcheck disable=SC1091
source "$LINTEL_SHELL_RUN/env"
unset DISPLAY
export WAYLAND_DISPLAY=$LINTEL_WAYLAND_DISPLAY WINIT_UNIX_BACKEND=wayland LINTEL_SHELL_LOG=1
out=$LINTEL_SHELL_RUN/probe-wl.out
err=$LINTEL_SHELL_RUN/probe-wl.err

failures=0
check() { if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi; }
drive() { python3 "$here/drive.py"; }
box() { python3 "$here/capture.py" "$shots/$1.png" && python3 "$here/windowbox.py" "$shots/$1.png" "$shots/backdrop.png"; }
# The last "resized" line: WIDTH HEIGHT MAXIMISED, physical pixels of the whole surface.
lastsize() { grep resized "$err" | tail -1 | sed -n 's/shell: resized: \([0-9]*\)x\([0-9]*\) .*maximised=\(.*\)/\1 \2 \3/p'; }
# Mean blue of a screenshot's pixel row segment: for "is the shadow darker than the backdrop".
blue() { python3 -c "
import sys
from PIL import Image
image = Image.open(sys.argv[1]).convert('RGB')
x, y = int(sys.argv[2]), int(sys.argv[3])
print(sum(image.getpixel((x + dx, y))[2] for dx in range(-20, 21)) // 41)
" "$@"; }

python3 "$here/capture.py" "$shots/backdrop.png"

pass() {
	local renderer=$1
	echo "=== renderer: $renderer"
	export LINTEL_RENDERER=$renderer
	(ulimit -v 8000000; exec "$probe" >"$out" 2>"$err") &
	pid=$!
	sleep 4
	grep -E "presenter|session|margin|clipboard" "$err" | head -5 | cut -c1-200
	read -r x0 y0 x1 y1 <<<"$(box "$renderer-01-start")"
	echo "window box: $x0,$y0 to $x1,$y1"
	check "$renderer: the visible frame is 960x640 (the 24 px shadow margin is outside it)" "$([ $((x1 - x0)) = 960 ] && [ $((y1 - y0)) = 640 ] && echo yes || echo no)"
	read -r w h _ <<<"$(lastsize)"
	check "$renderer: the surface is the frame plus 24 px on every side (1008x688)" "$([ "$w" = 1008 ] && [ "$h" = 688 ] && grep -q 'shadow margin 24 px' "$err" && echo yes || echo no)"
	# The shadow is darker than the backdrop just below the frame, and gone far below it.
	near=$(blue "$shots/$renderer-01-start.png" $(((x0 + x1) / 2)) $((y1 + 5)))
	far=$(blue "$shots/$renderer-01-start.png" $(((x0 + x1) / 2)) $((y1 + 60)))
	echo "blue below the frame: 5 px $near, 60 px $far"
	check "$renderer: the shadow darkens the backdrop below the frame" "$([ "$near" -lt $((far - 6)) ] && echo yes || echo no)"

	printf 'goto %s %s\ndown\nsleep 0.3\nmove 150 90\nsleep 0.3\nup\nsleep 0.8\n' $(((x0 + x1) / 2)) $((y0 + 20)) | drive
	read -r a0 b0 a1 b1 <<<"$(box "$renderer-02-dragged")"
	check "$renderer: dragging the strip moves the window" "$([ $((a0 - x0)) -ge 100 ] && [ $((b0 - y0)) -ge 60 ] && echo yes || echo no)"

	printf 'goto %s %s\nclick\nsleep 3\n' $((a0 + 76)) $((b0 + 74)) | drive
	read -r m0 n0 m1 n1 <<<"$(box "$renderer-03-maximised")"
	echo "maximised box: $m0,$n0 to $m1,$n1"
	read -r w h maximised <<<"$(lastsize)"
	check "$renderer: the OK button maximises to the whole screen" "$([ "$m0" -le 1 ] && [ "$n0" -le 1 ] && [ "$m1" -ge 1590 ] && [ "$n1" -ge 990 ] && echo yes || echo no)"
	check "$renderer: maximised drops the shadow margin: the surface is 1600x1000" "$([ "$w" = 1600 ] && [ "$h" = 1000 ] && [ "$maximised" = true ] && echo yes || echo no)"
	printf 'goto %s %s\nclick\nsleep 3\n' 76 74 | drive
	read -r r0 s0 r1 s1 <<<"$(box "$renderer-04-restored")"
	read -r w h maximised <<<"$(lastsize)"
	check "$renderer: the OK button restores the 960x640 frame and the margin" "$([ $((r1 - r0)) = 960 ] && [ $((s1 - s0)) = 640 ] && [ "$w" = 1008 ] && [ "$maximised" = false ] && echo yes || echo no)"

	# Inside the frame: 3 px in from the right edge resizes.
	printf 'goto %s %s\ndown\nsleep 0.3\nmove 80 0\nsleep 0.3\nup\nsleep 0.8\n' $((r1 - 3)) $(((s0 + s1) / 2)) | drive
	read -r e0 f0 e1 f1 <<<"$(box "$renderer-05-resized-edge")"
	check "$renderer: dragging the right edge from inside widens the window" "$([ $((e1 - e0)) -gt $((r1 - r0 + 50)) ] && echo yes || echo no)"
	# From the shadow: 5 px outside the frame is still the resize zone.
	printf 'goto %s %s\ndown\nsleep 0.3\nmove -60 0\nsleep 0.3\nup\nsleep 0.8\n' $((e1 + 5)) $(((f0 + f1) / 2)) | drive
	read -r g0 j0 g1 j1 <<<"$(box "$renderer-06-resized-from-shadow")"
	check "$renderer: dragging from 5 px outside the frame, in the shadow, resizes" "$([ $((e1 - e0)) -gt $((g1 - g0 + 40)) ] && echo yes || echo no)"
	# Far in the shadow (16 px out) is not the window: the press does nothing.
	printf 'goto %s %s\ndown\nsleep 0.3\nmove 80 0\nsleep 0.3\nup\nsleep 0.8\n' $((g1 + 16)) $(((j0 + j1) / 2)) | drive
	read -r k0 l0 k1 l1 <<<"$(box "$renderer-07-far-shadow")"
	check "$renderer: a press 16 px outside the frame does not resize it (the input region ends at 8)" "$([ $((k1 - k0)) = $((g1 - g0)) ] && echo yes || echo no)"

	printf 'goto %s %s\nclick\nsleep 0.3\ntype Hi\nsleep 0.5\n' $((k0 + 216)) $((l0 + 124)) | drive
	check "$renderer: typing inserts at the field" "$(grep -q 'field="Hi"' "$out" && echo yes || echo no)"

	# Super+Left tiles the window: the compositor owns this; the margin and corners drop.
	printf 'goto %s %s\nclick\nkeydown Super_L\nkey Left\nkeyup Super_L\nsleep 3\n' $((k0 + 600)) $((l0 + 300)) | drive
	read -r t0 u0 t1 u1 <<<"$(box "$renderer-08-tiled")"
	read -r w h _ <<<"$(lastsize)"
	echo "tiled box: $t0,$u0 to $t1,$u1; surface ${w}x${h}"
	check "$renderer: Super+Left tiles to the left half, with no shadow margin" "$([ "$t0" -le 2 ] && [ "$((t1 - t0))" -ge 790 ] && [ "$((t1 - t0))" -le 800 ] && [ "$w" -le 800 ] && [ "$h" -ge 990 ] && echo yes || echo no)"
	kill "$pid" 2>/dev/null
	wait "$pid" 2>/dev/null
}

pass gpu
pass cpu
unset LINTEL_RENDERER
[ "$started_session" = yes ] && bash "$here/session.sh" stop
echo "failures: $failures"
exit $((failures > 0))
