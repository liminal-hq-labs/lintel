#!/usr/bin/env bash
# The window chrome on a real X11 window: buttons, drag, double click, the window menu, styles.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Runs the gallery's `chrome` example in a private headless mutter and drives it with real pointer
# and key input: the three buttons, a drag, a double click on the bar, the window menu (right click,
# Escape), the unfocused look, and a screenshot of each controls style.
# Usage: chrome.sh PATH_TO_CHROME_EXAMPLE [SCREENSHOT_DIR]
# Needs the same tools as x11.sh: mutter, xdotool, import (ImageMagick), python3 with dbus and gi,
# and pipewire. Prints PASS or FAIL for each check and exits 1 on any FAIL.

set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
app=${1:?path to the chrome example}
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
err=$LINTEL_SHELL_RUN/chrome.err
scratch=$LINTEL_SHELL_RUN/chrome-shots
mkdir -p "$scratch"

failures=0
check() { # name, "yes" or "no"
	if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi
}
drive() { python3 "$here/drive.py"; }
geometry() { # window id -> "x y w h"
	xdotool getwindowgeometry "$1" | awk '/Position/ {split($2,p,","); x=p[1]; y=p[2]} /Geometry/ {split($2,s,"x"); print x, y, s[1], s[2]}'
}
shot() { # name, window id: into the scratch folder, and the evidence folder if there is one
	import -window "$2" "$scratch/$1.png"
	[ -n "$shots" ] && cp "$scratch/$1.png" "$shots/$1.png"
	return 0
}
pixel() { # image x y -> "r g b"
	convert "$1" -format '%[fx:int(255*p{'"$2,$3"'}.r)] %[fx:int(255*p{'"$2,$3"'}.g)] %[fx:int(255*p{'"$2,$3"'}.b)]' info:
}
windows() { xdotool search --class lintel-chrome | sort -n; }
start() { # style: starts the example, sets $pid and $win
	(ulimit -v 6000000; LINTEL_CHROME_STYLE=$1 LINTEL_CHROME_PIN=1 exec "$app" >/dev/null 2>>"$err") &
	pid=$!
	sleep 2.5
	win=$(windows | tail -1)
	[ -n "$win" ] || { echo "FAIL  no window appeared for $1"; kill "$pid" 2>/dev/null; exit 1; }
}
stop() { kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; sleep 0.5; }

start gnome
read -r x0 y0 w0 h0 <<<"$(geometry "$win")"
echo "start: $x0,$y0 ${w0}x${h0}"
check "the window opens undecorated at 720x420 on X11" "$([ "$w0" = 720 ] && [ "$h0" = 420 ] && grep -q 'session: X11' "$err" && echo yes || echo no)"
shot gnome-01-focused "$win"

# Hover the close button: GNOME's close turns red (the danger colour).
close_x=$((w0 - 22))
max_x=$((w0 - 52))
min_x=$((w0 - 82))
printf 'goto %s %s\nsleep 0.5\n' $((x0 + close_x)) $((y0 + 20)) | drive
shot gnome-02-close-hover "$win"
read -r r g b <<<"$(pixel "$scratch/gnome-02-close-hover.png" $((close_x - 9)) 20)"
echo "close button fill under the pointer: $r $g $b"
check "hovering the close button fills it with the danger colour" "$([ "$r" -gt 200 ] && [ "$g" -lt 120 ] && echo yes || echo no)"

# Right click the bar: the window menu opens inside the window; Escape closes it.
printf 'goto %s %s\nsleep 0.3\nrightclick\nsleep 0.8\n' $((x0 + 300)) $((y0 + 20)) | drive
shot gnome-03-menu "$win"
check "a right click on the bar opens the window menu (the picture changes)" "$(cmp -s "$scratch/gnome-01-focused.png" "$scratch/gnome-03-menu.png" && echo no || echo yes)"
printf 'key Tab\nkey Tab\nkey Tab\nkey Tab\nkey Tab\nsleep 0.2\nkey Down\nsleep 0.3\n' | drive
shot gnome-04-menu-keyboard "$win"
printf 'key Escape\nsleep 0.6\n' | drive
printf 'goto %s %s\nsleep 0.5\n' $((x0 + 300)) $((y0 + 200)) | drive
shot gnome-05-menu-closed "$win"
check "Escape closes the window menu (the picture is the start picture again)" "$(cmp -s "$scratch/gnome-01-focused.png" "$scratch/gnome-05-menu-closed.png" && echo yes || echo no)"
# A press outside the menu closes it too.
printf 'goto %s %s\nrightclick\nsleep 0.6\ngoto %s %s\nclick\nsleep 0.6\n' $((x0 + 300)) $((y0 + 20)) $((x0 + 600)) $((y0 + 300)) | drive
shot gnome-06-after-outside-click "$win"
check "a click outside the menu closes it" "$(cmp -s "$scratch/gnome-01-focused.png" "$scratch/gnome-06-after-outside-click.png" && echo yes || echo no)"

# Drag the bar by empty space.
printf 'goto %s %s\ndown\nsleep 0.2\nmove 150 90\nsleep 0.2\nup\nsleep 0.6\n' $((x0 + 200)) $((y0 + 20)) | drive
read -r x1 y1 w1 h1 <<<"$(geometry "$win")"
echo "after drag: $x1,$y1"
check "dragging empty bar space moves the window" "$([ $((x1 - x0)) -ge 100 ] && [ $((y1 - y0)) -ge 60 ] && echo yes || echo no)"

# Double click on empty bar space maximises; another restores.
printf 'goto %s %s\nclick\nclick\nsleep 1.2\n' $((x1 + 200)) $((y1 + 20)) | drive
read -r xm ym wm hm <<<"$(geometry "$win")"
echo "after double click: $xm,$ym ${wm}x${hm}"
check "a double click on the bar maximises" "$([ "$wm" -gt "$w1" ] && [ "$hm" -gt "$h1" ] && echo yes || echo no)"
shot gnome-07-maximised "$win"
printf 'goto %s %s\nclick\nclick\nsleep 1.2\n' $((xm + 200)) $((ym + 20)) | drive
read -r xr yr wr hr <<<"$(geometry "$win")"
check "a second double click restores" "$([ "$wr" = "$w1" ] && [ "$hr" = "$h1" ] && echo yes || echo no)"

# The maximise button maximises and the same button restores.
printf 'goto %s %s\nclick\nsleep 1.2\n' $((xr + max_x)) $((yr + 20)) | drive
read -r xm ym wm hm <<<"$(geometry "$win")"
check "the maximise button maximises" "$([ "$wm" -gt "$w1" ] && echo yes || echo no)"
printf 'goto %s %s\nclick\nsleep 1.2\n' $((xm + wm - 52)) $((ym + 20)) | drive
read -r xr yr wr hr <<<"$(geometry "$win")"
check "the restore button restores" "$([ "$wr" = "$w1" ] && [ "$hr" = "$h1" ] && echo yes || echo no)"

# The minimise button hides the window.
printf 'goto %s %s\nclick\nsleep 1.2\n' $((xr + min_x)) $((yr + 20)) | drive
visible=$(xprop -id "$win" _NET_WM_STATE | grep -c HIDDEN)
check "the minimise button minimises the window" "$([ "$visible" = 1 ] && echo yes || echo no)"
xdotool windowmap "$win" 2>/dev/null; xdotool windowactivate "$win" 2>/dev/null; sleep 1
stop

# The unfocused look: a second window takes the focus and the first dims its bar.
start gnome
first=$win
shot gnome-08-before-unfocus "$first"
LINTEL_CHROME_STYLE=kde "$app" >/dev/null 2>>"$err" &
second_pid=$!
sleep 2.5
shot gnome-09-unfocused "$first"
check "an unfocused window draws a quieter bar (the picture changes)" "$(cmp -s "$scratch/gnome-08-before-unfocus.png" "$scratch/gnome-09-unfocused.png" && echo no || echo yes)"
kill "$second_pid" 2>/dev/null; wait "$second_pid" 2>/dev/null
stop

# Each controls style on a real window.
for style in kde cinnamon win11; do
	start "$style"
	shot "$style-01-focused" "$win"
	read -r xs ys ws hs <<<"$(geometry "$win")"
	printf 'goto %s %s\nsleep 0.5\n' $((xs + ws - 22)) $((ys + 20)) | drive
	shot "$style-02-close-hover" "$win"
	stop
done

# The Close button ends the app.
start gnome
read -r xz yz wz hz <<<"$(geometry "$win")"
printf 'goto %s %s\nclick\nsleep 1\n' $((xz + wz - 22)) $((yz + 20)) | drive
sleep 0.5
check "the close button ends the app" "$(kill -0 "$pid" 2>/dev/null && echo no || echo yes)"
kill -0 "$pid" 2>/dev/null && kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
[ "$started_session" = yes ] && bash "$here/session.sh" stop
echo "failures: $failures"
exit $((failures > 0))
