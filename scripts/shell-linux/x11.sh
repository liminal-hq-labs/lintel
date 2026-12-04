#!/usr/bin/env bash
# The Linux shell on X11: window behaviour, scripted with real input.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Drag, maximise, resize, typing, the clipboard and a modal dialog, with real pointer and key input
# through a private headless mutter's Xwayland.
# Usage: x11.sh PATH_TO_PROBE_EXAMPLE [SCREENSHOT_DIR]
# Run `session.sh start` first (this script starts and stops one itself if none is running).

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
out=$LINTEL_SHELL_RUN/probe.out
err=$LINTEL_SHELL_RUN/probe.err

failures=0
check() { # name, "yes" or "no"
	if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi
}
drive() { python3 "$here/drive.py"; }
geometry() { # window id -> "x y w h"
	xdotool getwindowgeometry "$1" | awk '/Position/ {split($2,p,","); x=p[1]; y=p[2]} /Geometry/ {split($2,s,"x"); print x, y, s[1], s[2]}'
}
shot() { [ -n "$shots" ] && import -window "${2:-$win}" "$shots/$1.png"; }
windows() { xdotool search --class lintel-probe | sort -n; }

renderer=${LINTEL_TEST_RENDERER:-cpu}
# A stand-in portal, so the desktop's appearance (and with it where the title bar puts the app
# menu button) does not depend on the machine the test runs on.
portal_fifo=$LINTEL_SHELL_RUN/x11-portal.fifo
rm -f "$portal_fifo"
mkfifo "$portal_fifo"
python3 "$here/fake-portal.py" <"$portal_fifo" >"$LINTEL_SHELL_RUN/x11-portal.out" 2>&1 &
portal_pid=$!
exec 8>"$portal_fifo"
for _ in $(seq 1 50); do grep -q '^ready' "$LINTEL_SHELL_RUN/x11-portal.out" && break; sleep 0.1; done
stop_portal() { echo quit >&8; exec 8>&-; wait "$portal_pid" 2>/dev/null; rm -f "$portal_fifo"; }
# The GPU path maps a lot of address space for the driver, so its cap is higher.
cap=6000000; [ "$renderer" = cpu ] || cap=24000000
(ulimit -v $cap; exec "$probe" --renderer "$renderer" >"$out" 2>"$err") &
pid=$!
sleep 2.5
win=$(windows | head -1)
if [ -z "$win" ] && grep -q "was asked for but is unavailable" "$err"; then
	echo "SKIP  no GPU adapter on this machine, so the gpu renderer cannot run: $(grep -m1 unavailable "$err")"
	stop_portal
	[ "$started_session" = yes ] && bash "$here/session.sh" stop
	exit 0
fi
[ -n "$win" ] || { echo "FAIL  no window appeared"; kill "$pid" 2>/dev/null; exit 1; }
read -r x0 y0 w0 h0 <<<"$(geometry "$win")"
echo "start: $x0,$y0 ${w0}x${h0}"
check "the window opens undecorated at 960x640 on X11 with no shadow margin" "$([ "$w0" = 960 ] && [ "$h0" = 640 ] && grep -q 'session: X11' "$err" && echo yes || echo no)"
check "the shell presents with the $renderer renderer it was asked for" "$(grep -q "presenter: ${renderer^^}" "$err" && echo yes || echo no)"
echo "presenter: $(grep -m1 'presenter:' "$err")"
shot 01-start

# Drag by the strip.
printf 'goto %s %s\ndown\nsleep 0.2\nmove 150 90\nsleep 0.2\nup\nsleep 0.6\n' $((x0 + 300)) $((y0 + 20)) | drive
read -r x1 y1 w1 h1 <<<"$(geometry "$win")"
echo "after drag: $x1,$y1"
check "dragging the strip moves the window" "$([ $((x1 - x0)) -ge 100 ] && [ $((y1 - y0)) -ge 60 ] && echo yes || echo no)"
shot 02-dragged

# Maximise with the OK button, restore with the same button. The buttons are 120x36 at (16,56).
printf 'goto %s %s\nclick\nsleep 1.2\n' $((x1 + 76)) $((y1 + 74)) | drive
read -r xm ym wm hm <<<"$(geometry "$win")"
echo "after maximise: $xm,$ym ${wm}x${hm}"
check "the OK button maximises" "$([ "$wm" -gt "$w1" ] && [ "$hm" -gt "$h1" ] && echo yes || echo no)"
check "the shell was told the window is maximised" "$(grep -q 'maximised=true' "$err" && echo yes || echo no)"
shot 03-maximised
printf 'goto %s %s\nclick\nsleep 1.2\n' $((xm + 76)) $((ym + 74)) | drive
read -r xr yr wr hr <<<"$(geometry "$win")"
echo "after restore: $xr,$yr ${wr}x${hr}"
check "the OK button restores" "$([ "$wr" = "$w1" ] && [ "$hr" = "$h1" ] && echo yes || echo no)"
shot 04-restored

# Resize from the right edge, then the bottom right corner.
printf 'goto %s %s\ndown\nsleep 0.2\nmove 80 0\nsleep 0.2\nup\nsleep 0.6\n' $((xr + wr - 3)) $((yr + hr / 2)) | drive
read -r xe ye we he <<<"$(geometry "$win")"
echo "after right-edge resize: ${we}x${he}"
check "dragging the right edge widens the window and leaves the height" "$([ "$we" -gt "$wr" ] && [ "$he" = "$hr" ] && echo yes || echo no)"
printf 'goto %s %s\ndown\nsleep 0.2\nmove 60 50\nsleep 0.2\nup\nsleep 0.6\n' $((xe + we - 3)) $((ye + he - 3)) | drive
read -r xc yc wc hc <<<"$(geometry "$win")"
echo "after corner resize: ${wc}x${hc}"
check "dragging the bottom right corner resizes both ways" "$([ "$wc" -gt "$we" ] && [ "$hc" -gt "$he" ] && echo yes || echo no)"
shot 05-resized
printf 'goto %s %s\ndown\nsleep 0.2\nmove -60 -50\nsleep 0.2\nup\nsleep 0.6\n' $((xc + wc - 3)) $((yc + hc - 3)) | drive

# Typing and the clipboard in the field at (16,108), 400x32.
read -r xt yt wt ht <<<"$(geometry "$win")"
printf 'goto %s %s\nclick\nsleep 0.3\ntype Hi\nsleep 0.3\nkeydown Control_L\nkey a\nkeyup Control_L\nkeydown Control_L\nkey c\nkeyup Control_L\nsleep 0.3\nkeydown Control_L\nkey v\nkeyup Control_L\nsleep 0.6\n' $((xt + 216)) $((yt + 124)) | drive
check "typing inserts at the field" "$(grep -q 'field="Hi"' "$out" && echo yes || echo no)"
check "Ctrl+C then Ctrl+V pastes through the system clipboard" "$(grep -q 'field="HiHi"' "$out" && echo yes || echo no)"
shot 06-typed

# Modifier keys reach core, so a Shift-click and a Ctrl-click are told from a plain click (lists
# need them). The field is at (16,108).
printf 'goto %s %s\nclick\nsleep 0.3\nkeydown Shift_L\nclick\nkeyup Shift_L\nsleep 0.3\nkeydown Control_L\nclick\nkeyup Control_L\nsleep 0.3\nclick\nsleep 0.4\n' $((xt + 216)) $((yt + 124)) | drive
clicks=$(grep '^click:' "$out" | tail -4 | tr '\n' ' ')
echo "clicks: $clicks"
check "a plain click arrives with no modifier held" "$(echo "$clicks" | grep -q 'click: shift=false ctrl=false click: shift=true ctrl=false' && echo yes || echo no)"
check "a Shift-click arrives with Shift held and a Ctrl-click with Ctrl held" "$(echo "$clicks" | grep -q 'shift=true ctrl=false' && echo "$clicks" | grep -q 'shift=false ctrl=true' && echo yes || echo no)"
check "a click after the keys are released is plain again" "$(echo "$clicks" | grep -q 'click: shift=false ctrl=true click: shift=false ctrl=false' && echo yes || echo no)"

# The app menu: the button at the title bar's start opens it over the page, an item runs, and F10
# opens it from the keyboard. With the portal's layout `appmenu:minimize,maximize,close` the
# button is at (24,20); the items are Open (y 55), Quit (y 83) and About (y 118).
read -r xa ya wa ha <<<"$(geometry "$win")"
printf 'goto %s %s\nclick\nsleep 0.8\n' $((xa + 24)) $((ya + 20)) | drive
shot 06b-app-menu
printf 'goto %s %s\nclick\nsleep 0.6\n' $((xa + 48)) $((ya + 118)) | drive
check "the app menu button opens the menu and its About item runs" "$(grep -q 'menu: about' "$out" && echo yes || echo no)"
printf 'goto %s %s\nclick\nsleep 0.5\nkey Escape\nsleep 0.4\nkey F10\nsleep 0.6\nkey a\nsleep 0.6\n' $((xa + 500)) $((ya + 400)) | drive
check "F10 opens the menu from the keyboard and the mnemonic A runs About again" "$([ "$(grep -c 'menu: about' "$out")" = 2 ] && echo yes || echo no)"

# The dialog: Cancel opens it; it is centred over the parent and modal.
read -r xp yp wp hp <<<"$(geometry "$win")"
printf 'goto %s %s\nclick\nsleep 1.5\n' $((xp + 204)) $((yp + 74)) | drive
count=$(windows | wc -l)
check "the Cancel button opens a second window" "$([ "$count" = 2 ] && echo yes || echo no)"
dialog=$(windows | tail -1)
if [ "$count" = 2 ]; then
	read -r xd yd wd hd <<<"$(geometry "$dialog")"
	echo "dialog: $xd,$yd ${wd}x${hd}; parent $xp,$yp ${wp}x${hp}"
	dx=$(( (xd + wd / 2) - (xp + wp / 2) )); dy=$(( (yd + hd / 2) - (yp + hp / 2) ))
	check "the dialog is centred over its parent (within 2 px)" "$([ "${dx#-}" -le 2 ] && [ "${dy#-}" -le 2 ] && echo yes || echo no)"
	check "the dialog is a dialog-type window" "$(xprop -id "$dialog" _NET_WM_WINDOW_TYPE | grep -q DIALOG && echo yes || echo no)"
	shot 07-dialog "$dialog"
	shot 07-dialog-parent
	# A click on the parent's OK button while the dialog is open does nothing.
	printf 'goto %s %s\nclick\nsleep 1.2\n' $((xp + 76)) $((yp + 74)) | drive
	read -r xq yq wq hq <<<"$(geometry "$win")"
	check "the parent ignores a click while the modal dialog is open" "$([ "$wq" = "$wp" ] && [ "$hq" = "$hp" ] && echo yes || echo no)"
	# Close the dialog with its own button at (16,16)..(136,52).
	read -r xd yd wd hd <<<"$(geometry "$dialog")"
	printf 'goto %s %s\nclick\nsleep 1\n' $((xd + 76)) $((yd + 34)) | drive
	check "the dialog's Close button closes it" "$([ "$(windows | wc -l)" = 1 ] && grep -q 'dialog closed' "$out" && echo yes || echo no)"
	# The parent works again.
	printf 'goto %s %s\nclick\nsleep 1.2\n' $((xp + 76)) $((yp + 74)) | drive
	read -r xq yq wq hq <<<"$(geometry "$win")"
	check "the parent takes input again after the dialog closes" "$([ "$wq" -gt "$wp" ] && echo yes || echo no)"
	printf 'goto %s %s\nclick\nsleep 1.2\n' $((xq + 76)) $((yq + 74)) | drive
fi

# The Close button quits the app. It is at (272,56)..(392,92) from the window's origin.
read -r xz yz wz hz <<<"$(geometry "$win")"
printf 'goto %s %s\nclick\nsleep 1\n' $((xz + 332)) $((yz + 74)) | drive
sleep 0.5
check "the Close button ends the app" "$(kill -0 "$pid" 2>/dev/null && echo no || echo yes)"
kill -0 "$pid" 2>/dev/null && kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
stop_portal
[ "$started_session" = yes ] && bash "$here/session.sh" stop
echo "failures: $failures"
exit $((failures > 0))
