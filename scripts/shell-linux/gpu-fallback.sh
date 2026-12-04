#!/usr/bin/env bash
# The GPU renderer falling back to the CPU in a real window when its device is lost.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Runs the probe with `--renderer gpu` and `LINTEL_SHELL_SIMULATE_DEVICE_LOSS=6`, which destroys the
# GPU device on the sixth frame. The check is that the shell says it switched to the CPU, keeps
# drawing into the same window, and that the window looks the same before and after.
# Usage: gpu-fallback.sh PATH_TO_PROBE_EXAMPLE [SCREENSHOT_DIR]
# Needs the tools x11.sh needs. Prints PASS, FAIL or SKIP for each check and exits 1 on any FAIL.

set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
probe=${1:?path to the probe example}
shots=${2:-}
export LINTEL_SHELL_RUN=${LINTEL_SHELL_RUN:-/tmp/lintel-shell-run}
started_session=no
if [ ! -f "$LINTEL_SHELL_RUN/env" ]; then
	bash "$here/session.sh" start || exit 1
	started_session=yes
fi
# shellcheck disable=SC1091
source "$LINTEL_SHELL_RUN/env"
export DISPLAY=$LINTEL_X11_DISPLAY XAUTHORITY=$LINTEL_X11_AUTH
unset WAYLAND_DISPLAY
export WINIT_UNIX_BACKEND=x11 LINTEL_SHELL_LOG=1
err=$LINTEL_SHELL_RUN/fallback.err
failures=0
check() { # name, "yes" or "no"
	if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi
}
finish() {
	[ "$started_session" = yes ] && bash "$here/session.sh" stop
	echo "failures: $failures"
	exit $((failures > 0))
}

(ulimit -v 24000000; LINTEL_SHELL_SIMULATE_DEVICE_LOSS=6 exec "$probe" --renderer gpu >/dev/null 2>"$err") &
pid=$!
sleep 3
win=$(xdotool search --class lintel-probe | sort -n | head -1)
if [ -z "$win" ] && grep -q "was asked for but is unavailable" "$err"; then
	echo "SKIP  no GPU adapter on this machine, so the fall back cannot be tried"
	finish
fi
[ -n "$win" ] || { echo "FAIL  no window appeared"; kill "$pid" 2>/dev/null; exit 1; }
before=$LINTEL_SHELL_RUN/fallback-before.png
after=$LINTEL_SHELL_RUN/fallback-after.png
import -window "$win" "$before"
check "the window starts on the GPU" "$(grep -q 'presenter: GPU' "$err" && echo yes || echo no)"
# Enough input to draw past the sixth frame: hovers, then a click on empty space.
read -r x y < <(xdotool getwindowgeometry "$win" | awk '/Position/ {split($2,p,","); print p[1], p[2]}')
printf 'goto %s %s\nsleep 0.3\nmove 40 40\nsleep 0.3\nmove 40 40\nsleep 0.3\nmove 40 40\nsleep 0.3\nclick\nsleep 0.5\nmove -20 -20\nsleep 0.5\n' $((x + 300)) $((y + 200)) | python3 "$here/drive.py"
sleep 1
import -window "$win" "$after"
check "the device was destroyed on the sixth frame" "$(grep -q 'destroying the GPU device on frame 6' "$err" && echo yes || echo no)"
check "the shell switched to the CPU renderer and said so" "$(grep -q 'switching to the CPU renderer' "$err" && grep -q 'presenting on the CPU now' "$err" && echo yes || echo no)"
check "no frame failed to present around the switch" "$(grep -q 'present failed' "$err" && echo no || echo yes)"
check "the window kept its size" "$([ "$(identify -format '%wx%h' "$before")" = "$(identify -format '%wx%h' "$after")" ] && echo yes || echo no)"
differing=$(compare -fuzz 10% -metric AE "$before" "$after" null: 2>&1 | awk '{print $1}')
check "the window looks the same on the CPU as it did on the GPU, within a 10% colour fuzz for anti-aliasing (differing pixels: $differing)" "$([ "${differing:-1}" = 0 ] && echo yes || echo no)"
if [ -n "$shots" ]; then
	cp "$before" "$shots/gpu-fallback-before.png"
	cp "$after" "$shots/gpu-fallback-after.png"
fi
kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
finish
