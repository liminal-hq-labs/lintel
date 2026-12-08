#!/usr/bin/env bash
# A dialog is transient for its parent on X11: WM_TRANSIENT_FOR names the parent window.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Runs the `dialogs` example under Xvfb (never on the desktop) and presses its Confirm button with
# xdotool. Xvfb has no window manager, so this checks the hint a window manager acts on, not the
# stacking itself. Usage: transient.sh PATH_TO_DIALOGS_EXAMPLE

set -uo pipefail
example=${1:?path to the dialogs example}
if [ "${LINTEL_TRANSIENT_INNER:-}" != 1 ]; then
	unset WAYLAND_DISPLAY
	export XDG_SESSION_TYPE=x11 WINIT_UNIX_BACKEND=x11 LINTEL_TRANSIENT_INNER=1
	exec xvfb-run -a -s "-screen 0 1280x800x24" bash "$0" "$example"
fi

failures=0
check() { if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi }
windows() { xdotool search --class lintel-dialogs | sort -n; }

"$example" >/dev/null 2>&1 &
pid=$!
sleep 3
parent=$(windows | head -1)
[ -n "$parent" ] || { echo "FAIL  no window appeared"; kill "$pid" 2>/dev/null; exit 1; }
eval "$(xdotool getwindowgeometry --shell "$parent")"
# The Confirm button: 140 by 36 at (20, 48) in the window.
xdotool mousemove $((X + 20 + 70)) $((Y + 66)) click 1
sleep 2
check "the Confirm button opens a second window" "$([ "$(windows | wc -l)" = 2 ] && echo yes || echo no)"
dialog=$(windows | tail -1)
transient=$(xprop -id "$dialog" WM_TRANSIENT_FOR 2>/dev/null)
echo "dialog hint: $transient"
check "the dialog is transient for the parent window" "$(grep -qi "window id # $(printf '0x%x' "$parent")" <<<"$transient" && echo yes || echo no)"
check "the parent is not transient for anything" "$(grep -q 'not found' <<<"$(xprop -id "$parent" WM_TRANSIENT_FOR 2>&1)" && echo yes || echo no)"
kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
echo "failures: $failures"
exit $((failures > 0))
