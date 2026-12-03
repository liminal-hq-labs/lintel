#!/usr/bin/env bash
# The Linux shell on Wayland, in a private headless mutter.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Drag, maximise, resize, tiling and the clipboard, with real pointer and key input and screenshots. This is mutter in a headless session,
# not the owner's GNOME or KDE (see OWNER-CHECK.md for those).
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
box() { python3 "$here/capture.py" "$shots/$1.png" && python3 "$here/windowbox.py" "$shots/$1.png"; }

(ulimit -v 8000000; exec "$probe" >"$out" 2>"$err") &
pid=$!
sleep 3
grep -E "presenter|session|margin|clipboard" "$err" | head -5
read -r x0 y0 x1 y1 <<<"$(box 01-start)"
echo "window box: $x0,$y0 to $x1,$y1"
check "the window shows on Wayland at 960x640 (the stand-in has no shadow margin)" "$([ $((x1 - x0)) = 960 ] && [ $((y1 - y0)) = 640 ] && grep -q 'session: Wayland' "$err" && echo yes || echo no)"
check "the shadow margin is dropped, because softbuffer presents XRGB (UIK-46)" "$(grep -q 'shadow margin dropped' "$err" && echo yes || echo no)"

printf 'goto %s %s\ndown\nsleep 0.3\nmove 150 90\nsleep 0.3\nup\nsleep 0.8\n' $(((x0 + x1) / 2)) $((y0 + 20)) | drive
read -r a0 b0 a1 b1 <<<"$(box 02-dragged)"
echo "after drag: $a0,$b0"
check "dragging the strip moves the window" "$([ $((a0 - x0)) -ge 100 ] && [ $((b0 - y0)) -ge 60 ] && echo yes || echo no)"

printf 'goto %s %s\nclick\nsleep 3\n' $((a0 + 76)) $((b0 + 74)) | drive
read -r m0 n0 m1 n1 <<<"$(box 03-maximised)"
echo "maximised box: $m0,$n0 to $m1,$n1"
check "the OK button maximises" "$([ "$m0" -le 1 ] && [ "$n0" -le 1 ] && [ "$m1" -ge 1590 ] && [ "$n1" -ge 990 ] && echo yes || echo no)"
printf 'goto %s %s\nclick\nsleep 3\n' 76 74 | drive
read -r r0 s0 r1 s1 <<<"$(box 04-restored)"
echo "restored box: $r0,$s0 to $r1,$s1"
check "the OK button restores" "$([ $((r1 - r0)) = 960 ] && [ $((s1 - s0)) = 640 ] && echo yes || echo no)"

# No margin on the stand-in, so the resize band is the 6 px just inside the frame.
printf 'goto %s %s\ndown\nsleep 0.3\nmove 80 0\nsleep 0.3\nup\nsleep 0.8\n' $((r1 - 3)) $(((s0 + s1) / 2)) | drive
read -r e0 f0 e1 f1 <<<"$(box 05-resized-edge)"
echo "after edge resize: $((e1 - e0))x$((f1 - f0)) (was $((r1 - r0))x$((s1 - s0)))"
check "dragging the right edge widens the window" "$([ $((e1 - e0)) -gt $((r1 - r0 + 50)) ] && echo yes || echo no)"
printf 'goto %s %s\ndown\nsleep 0.3\nmove 60 50\nsleep 0.3\nup\nsleep 0.8\n' $((e1 - 3)) $((f1 - 3)) | drive
read -r c0 d0 c1 d1 <<<"$(box 06-resized-corner)"
check "dragging the bottom right corner resizes both ways" "$([ $((c1 - c0)) -gt $((e1 - e0 + 30)) ] && [ $((d1 - d0)) -gt $((f1 - f0 + 20)) ] && echo yes || echo no)"

# Typing and the clipboard (pure Wayland: smithay-clipboard, since DISPLAY is unset).
printf 'goto %s %s\nclick\nsleep 0.3\ntype Hi\nsleep 0.3\nkeydown Control_L\nkey a\nkeyup Control_L\nkeydown Control_L\nkey c\nkeyup Control_L\nsleep 0.3\nkeydown Control_L\nkey v\nkeyup Control_L\nsleep 0.8\n' $((c0 + 216)) $((d0 + 124)) | drive
check "typing inserts at the field" "$(grep -q 'field="Hi"' "$out" && echo yes || echo no)"
# Known gap, recorded rather than failed: in this headless mutter a store through smithay-clipboard is
# never offered back ("selection is empty"), as in the spike. On the owner's desktop this is the
# pure-Wayland case, which OWNER-CHECK.md lists. With an X display (every real desktop has Xwayland)
# the shell uses the X11 path, which round-trips; the second run below checks that.
echo "$(grep -q 'field="HiHi"' "$out" && echo 'INFO  pure Wayland clipboard round-trips here' || echo 'KNOWN pure Wayland clipboard does not round-trip in the headless mutter (smithay-clipboard: selection is empty)')"
box 07-typed >/dev/null

# Super+Left tiles the window: the compositor owns this.
printf 'goto %s %s\nclick\nkeydown Super_L\nkey Left\nkeyup Super_L\nsleep 3\n' $((c0 + 600)) $((d0 + 300)) | drive
read -r t0 u0 t1 u1 <<<"$(box 08-tiled)"
echo "tiled box: $t0,$u0 to $t1,$u1"
check "Super+Left tiles to the left half" "$([ "$t0" -le 12 ] && [ $((t1 - t0)) -lt 1000 ] && [ $((t1 - t0)) -gt 600 ] && echo yes || echo no)"

kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null

# The default on a real desktop: Wayland window, X display present, so the clipboard takes the X11 path.
export DISPLAY=$LINTEL_X11_DISPLAY XAUTHORITY=$LINTEL_X11_AUTH
(ulimit -v 8000000; exec "$probe" >"$out" 2>"$err") &
pid=$!
sleep 3
read -r x0 y0 x1 y1 <<<"$(box 09-with-xdisplay)"
check "with an X display the clipboard takes the X11 path" "$(grep -q 'clipboard path: X11' "$err" && grep -q 'session: Wayland' "$err" && echo yes || echo no)"
printf 'goto %s %s\nclick\nsleep 0.3\ntype Hi\nsleep 0.3\nkeydown Control_L\nkey c\nkeyup Control_L\nsleep 0.3\nkeydown Control_L\nkey v\nkeyup Control_L\nsleep 0.8\n' $((x0 + 216)) $((y0 + 124)) | drive
check "Ctrl+C then Ctrl+V round-trips on a Wayland window through Xwayland" "$(grep -q 'field="HiHi"' "$out" && echo yes || echo no)"
kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null

# The shadow margin's geometry. The stand-in cannot show alpha, so LINTEL_STANDIN_MARGIN=1 has it claim it
# can: the window is then 8 px bigger on every side, the margin is a grey band, and the resize zones
# reach into it. (The soft shadow itself is the renderer's.)
unset DISPLAY
lastsize() { grep resized "$err" | tail -1 | sed -n 's/shell: resized: \([0-9]*\)x\([0-9]*\) .*maximised=\(.*\)/\1 \2 \3/p'; }
(ulimit -v 8000000; export LINTEL_STANDIN_MARGIN=1; exec "$probe" >"$out" 2>"$err") &
pid=$!
sleep 3
read -r w h _ <<<"$(lastsize)"
echo "window with margin: ${w}x${h}"
check "with a margin the window is the 960x640 frame plus 8 px on every side" "$([ "$w" = 976 ] && [ "$h" = 656 ] && echo yes || echo no)"
box 10-margin >/dev/null
# The visible frame's right edge is 8 px in from the window's right edge: press in the margin.
read -r x0 y0 x1 y1 <<<"$(python3 - "$shots/10-margin.png" <<'PY'
import sys
import numpy as np
from PIL import Image
pixels = np.asarray(Image.open(sys.argv[1]).convert("RGB")).astype(int)
band = (abs(pixels - 0x30).max(axis=2) < 4)
rows = np.where(band.sum(axis=1) > 400)[0]
cols = np.where(band.sum(axis=0) > 300)[0]
print(cols[0], rows[0], cols[-1] + 1, rows[-1] + 1)
PY
)"
echo "window box (margin band included): $x0,$y0 to $x1,$y1"
printf 'goto %s %s\ndown\nsleep 0.3\nmove 80 0\nsleep 0.3\nup\nsleep 0.8\n' $((x1 - 3)) $(((y0 + y1) / 2)) | drive
read -r w2 h2 _ <<<"$(lastsize)"
echo "after resizing from inside the margin: ${w2}x${h2}"
check "a press in the margin, 3 px from the window's edge, starts a resize" "$([ "$w2" -gt "$w" ] && [ "$h2" = "$h" ] && echo yes || echo no)"
printf 'goto %s %s\nclick\nsleep 2.5\n' $((x0 + 8 + 76)) $((y0 + 8 + 74)) | drive
read -r w3 h3 m3 <<<"$(lastsize)"
echo "after maximising: ${w3}x${h3} maximised=$m3"
check "maximising drops the margin: the window fills the 1600x1000 screen" "$([ "$w3" = 1600 ] && [ "$h3" = 1000 ] && [ "$m3" = true ] && echo yes || echo no)"
kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
[ "$started_session" = yes ] && bash "$here/session.sh" stop
echo "failures: $failures"
exit $((failures > 0))
