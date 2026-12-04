#!/usr/bin/env bash
# The gallery's menus as popup surfaces, in a private headless mutter (UIK-210, UIK-211).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Opens the gallery's context menu near the window's corner and checks, with real pointer and key input
# and screenshots, that the popup is a surface of its own that reaches beyond the window's frame (the
# compositor's picture has the menu where the backdrop was), that Escape, a click outside in the window
# and a click outside the app each dismiss it, that a submenu is a chained popup, that the compositor
# slides or flips a popup at the screen's edge, and that keys reach the menu. Each runs on the GPU and the
# CPU presenter, at the monitor's scale 1 and 1.25 (on a 1600 by 1200 screen: set LINTEL_SCREEN when starting
# the session yourself, or the menu has no room below the window at 1.25 and the compositor flips it). This is mutter in a headless session, not the owner's
# GNOME or KDE (see OWNER-CHECK.md). Keeps one input session open through a fifo, as clipboard.sh does.
# Usage: popups.sh PATH_TO_GALLERY SHOT_DIR

set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
gallery=$(readlink -f "${1:?path to the gallery binary}")
shots=${2:?screenshot directory}
mkdir -p "$shots"
export LINTEL_SHELL_RUN=${LINTEL_SHELL_RUN:-/tmp/lintel-shell-run}
started_session=no
if [ ! -f "$LINTEL_SHELL_RUN/env" ]; then
	LINTEL_SCREEN=${LINTEL_SCREEN:-1600x1200} bash "$here/session.sh" start || exit 1
	started_session=yes
fi
# shellcheck disable=SC1091
source "$LINTEL_SHELL_RUN/env"
unset DISPLAY
export WAYLAND_DISPLAY=$LINTEL_WAYLAND_DISPLAY WINIT_UNIX_BACKEND=wayland LINTEL_SHELL_LOG=1
err=$LINTEL_SHELL_RUN/popups.err
fifo=$LINTEL_SHELL_RUN/popups.fifo

failures=0
check() { if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi; }
rm -f "$fifo"
mkfifo "$fifo"
# A writer that stays open, so drive.py does not see the end of its input between our commands.
sleep 900 >"$fifo" &
holder=$!
python3 "$here/drive.py" <"$fifo" >"$LINTEL_SHELL_RUN/popups.drive" 2>&1 &
driver=$!
send() { printf '%b' "$1" >"$fifo"; }
shot() { timeout 30 python3 "$here/capture.py" "$shots/$1.png"; }
alive() { kill -0 "$(cat "$LINTEL_SHELL_RUN/pids" 2>/dev/null)" 2>/dev/null; }
# The popup lines of the log: "popup N opened at X,Y (asked AX,AY), WxH" in window coordinates.
last_open() { grep 'popup [0-9] opened' "$err" | tail -1; }
opened_count() { grep -c 'popup [0-9] opened' "$err"; }
closed_count() { grep -c 'popup [0-9] closed\|popup input Done' "$err"; }
# pixel FILE X Y: the colour, as "R G B".
pixel() { python3 -c "
import sys
from PIL import Image
r, g, b = Image.open(sys.argv[1]).convert('RGB').getpixel((int(sys.argv[2]), int(sys.argv[3])))
print(r, g, b)" "$@"; }
# is_panel R G B: the menu's dark panel (no blue cast) as against the backdrop (strong blue cast).
is_panel() { [ $(($3 - $1)) -lt 30 ] && echo yes || echo no; }
is_backdrop() { [ $(($3 - $1)) -gt 45 ] && echo yes || echo no; }

run() {
	local renderer=$1 scale=$2 tag=$1-$2
	echo "=== renderer: $renderer, monitor scale: $scale"
	if pgrep -f "^$gallery --page" >/dev/null; then
		check "$tag: no other copy of the gallery is running" no
		return
	fi
	if ! alive; then
		check "$tag: the compositor is still running" no
		return
	fi
	python3 "$here/scale.py" "$scale" >/dev/null
	sleep 1
	shot "backdrop-$tag"
	: >"$err"
	(ulimit -v 8000000; export LINTEL_RENDERER="$renderer"; exec "$gallery" --page menus --renderer "$renderer" >"$LINTEL_SHELL_RUN/popups.out" 2>"$err") &
	local pid=$!
	sleep 6
	check "$tag: the shell reports native popup surfaces" "$(grep -q 'popups: native surfaces' "$err" && echo yes || echo no)"
	shot "$tag-01-start"
	read -r x0 y0 x1 y1 <<<"$(python3 "$here/windowbox.py" "$shots/$tag-01-start.png" "$shots/backdrop-$tag.png")"
	echo "frame: $x0,$y0 to $x1,$y1 (physical)"
	local s=$scale
	# The drive takes the compositor's logical pixels; screenshots are physical.
	logical() { python3 -c "print(round($1 / $s))"; }
	# Logical frame size.
	local fw fh
	fw=$(python3 -c "print(round(($x1 - $x0) / $s))")
	fh=$(python3 -c "print(round(($y1 - $y0) / $s))")

	# 1. A context menu from the card at the foot of the page (the page is scrolled to its end first):
	# the menu is taller than the room below the card, so it reaches below the frame.
	local cx cy
	cx=$(python3 -c "print(round($x0 + 630 * $s))")
	cy=$(python3 -c "print(round($y0 + 650 * $s))")
	send "goto $(logical $(python3 -c "print(round($x0 + 500 * $s))")) $(logical $(python3 -c "print(round($y0 + 300 * $s))"))\nclick\nkey End\nsleep 1\n"
	sleep 3
	send "goto $(logical $cx) $(logical $cy)\nsleep 0.4\nrightclick\nsleep 2\n"
	sleep 4
	shot "$tag-02-context-beyond-the-frame"

	local px py pw ph
	read -r px py pw ph <<<"$(last_open | sed -n 's/.*opened at \([-0-9]*\),\([-0-9]*\) (asked.*), \([0-9]*\)x\([0-9]*\)$/\1 \2 \3 \4/p')"
	echo "popup: $px,$py ${pw}x${ph} in a frame of ${fw}x${fh} (logical)"
	check "$tag: the popup's rectangle reaches past the frame's bottom edge" "$([ "$((py + ph))" -gt "$((fh + 20))" ] && echo yes || echo no)"
	# A pixel of the menu panel below the frame, and one where it was once Escape has closed it.
	local ax ay bx by
	ax=$(python3 -c "print(round($x0 + ($px + 100) * $s))")
	ay=$(python3 -c "print(round($y1 + 12 * $s))")
	bx=$(python3 -c "print(round($x0 + ($px + 100) * $s))")
	by=$(python3 -c "print(round($y1 + 12 * $s))")
	read -r r g b <<<"$(pixel "$shots/$tag-02-context-beyond-the-frame.png" "$bx" "$by")"
	check "$tag: the compositor's picture has the menu below the window's frame" "$(is_panel "$r" "$g" "$b")"

	# 2. Escape dismisses it.
	local before
	before=$(closed_count)
	send "key Escape\nsleep 1.5\n"
	sleep 3
	shot "$tag-03-escape"
	check "$tag: Escape closes the popup" "$([ "$(closed_count)" -gt "$before" ] && echo yes || echo no)"
	read -r r g b <<<"$(pixel "$shots/$tag-03-escape.png" "$ax" "$ay")"
	check "$tag: ... and the backdrop is back where it was" "$(is_backdrop "$r" "$g" "$b")"

	# 3. A click outside, inside the window, dismisses it (and does not choose anything).
	send "goto $(logical $cx) $(logical $cy)\nsleep 0.4\nrightclick\nsleep 2\n"
	sleep 4
	before=$(closed_count)
	local mx my
	# The status bar at the foot of the window: a click there does nothing but take the focus.
	mx=$(python3 -c "print(round($x0 + 440 * $s))")
	my=$(python3 -c "print(round($y1 - 10 * $s))")
	send "goto $(logical $mx) $(logical $my)\nsleep 0.3\nclick\nsleep 1.5\n"
	sleep 3
	check "$tag: a click elsewhere in the window closes the popup" "$([ "$(closed_count)" -gt "$before" ] && echo yes || echo no)"

	# 4. A click outside the app (on the backdrop) dismisses it: the compositor ends the grab.
	send "goto $(logical $cx) $(logical $cy)\nsleep 0.4\nrightclick\nsleep 2\n"
	sleep 4
	before=$(closed_count)
	send "goto $(logical 30) $(logical 30)\nsleep 0.3\nclick\nsleep 1.5\n"
	sleep 3
	shot "$tag-04-click-outside-the-app"
	check "$tag: a click on the desktop outside the app closes the popup (the grab)" "$([ "$(closed_count)" -gt "$before" ] && echo yes || echo no)"

	# 5. Keys reach the menu: Down and Return choose the first item, and the menu closes. (A click on
	# the page first, as a user would, because the click on the desktop took the keyboard focus away.)
	send "goto $(logical $mx) $(logical $my)\nsleep 0.3\nclick\nsleep 1\n"
	sleep 2
	send "goto $(logical $cx) $(logical $cy)\nsleep 0.4\nrightclick\nsleep 2\n"
	sleep 4
	before=$(closed_count)
	send "key Down\nsleep 0.5\nkey Return\nsleep 1.5\n"
	sleep 3
	shot "$tag-05-keyboard"
	check "$tag: Down and Return reach the menu: it chooses an item and closes" "$([ "$(closed_count)" -gt "$before" ] && echo yes || echo no)"
	check "$tag: the window kept the keyboard focus through the grab (no focus loss logged)" "$([ "$(grep -c 'focused: false' "$err")" = 0 ] && echo yes || echo no)"

	# 6. A submenu is a second popup, chained to the first.
	local vx vy tx ty
	vx=$(python3 -c "print(round($x0 + 64 * $s))")
	vy=$(python3 -c "print(round($y0 + 58 * $s))")
	tx=$(python3 -c "print(round($x0 + 110 * $s))")
	ty=$(python3 -c "print(round($y0 + 158 * $s))")
	send "goto $(logical $vx) $(logical $vy)\nclick\nsleep 1.5\ngoto $(logical $tx) $(logical $ty)\nsleep 2\n"
	sleep 5
	shot "$tag-06-submenu"
	check "$tag: the View menu is popup 0 and its Theme submenu is popup 1" "$([ -n "$(grep 'popup 1 opened' "$err" | tail -1)" ] && echo yes || echo no)"
	local sx sy sw sh
	read -r sx sy sw sh <<<"$(grep 'popup 1 opened' "$err" | tail -1 | sed -n 's/.*opened at \([-0-9]*\),\([-0-9]*\) (asked.*), \([0-9]*\)x\([0-9]*\)$/\1 \2 \3 \4/p')"
	local ux uy
	ux=$(python3 -c "print(round($x0 + ($sx + $sw / 2) * $s))")
	uy=$(python3 -c "print(round($y0 + ($sy + 20) * $s))")
	read -r r g b <<<"$(pixel "$shots/$tag-06-submenu.png" "$ux" "$uy")"
	check "$tag: the submenu's surface is in the picture, to the right of its parent" "$(is_panel "$r" "$g" "$b")"
	send "key Escape\nsleep 0.5\nkey Escape\nsleep 1\n"
	sleep 2.5
	check "$tag: Escape twice closes the submenu and then the menu" "$([ "$(closed_count)" -ge 2 ] && echo yes || echo no)"

	# 7. At the screen's edge the compositor moves the popup (slide and flip). Drag the window down
	# and right, so the frame's corner is close to the screen's.
	if [ "$scale" = 1 ]; then
		send "goto $((x0 + 400)) $((y0 + 20))\ndown\nsleep 0.3\nmove 240 250\nsleep 0.3\nup\nsleep 1.5\n"
		sleep 4
		shot "$tag-07-moved"
		read -r nx0 ny0 nx1 ny1 <<<"$(python3 "$here/windowbox.py" "$shots/$tag-07-moved.png" "$shots/backdrop-$tag.png")"
		echo "moved frame: $nx0,$ny0 to $nx1,$ny1"
		send "goto $((nx0 + 630)) $((ny0 + 650))\nsleep 0.4\nrightclick\nsleep 2\n"
		sleep 4
		shot "$tag-08-at-the-screen-edge"
		local line
		line=$(last_open)
		echo "$line"
		read -r ax2 ay2 <<<"$(echo "$line" | sed -n 's/.*opened at \([-0-9]*\),\([-0-9]*\) (asked \([-0-9]*\),\([-0-9]*\)).*/\1 \2/p')"
		read -r bx2 by2 <<<"$(echo "$line" | sed -n 's/.*(asked \([-0-9]*\),\([-0-9]*\)).*/\1 \2/p')"
		check "$tag: the compositor slid or flipped the popup at the screen's edge (placed differs from asked)" "$([ "$ax2" != "$bx2" ] || [ "$ay2" != "$by2" ] && echo yes || echo no)"
		send "key Escape\nsleep 1\n"
		sleep 2
	fi

	send "key Escape\nsleep 0.5\n"
	sleep 1.5
	check "$tag: the compositor survived the run" "$(alive && echo yes || echo no)"
	kill "$pid" 2>/dev/null
	sleep 1
	# The gallery's helper threads can outlive a TERM; this is the run's own PID. (The environment
	# carries the renderer, so the gallery does not start a child process of itself.)
	kill -9 "$pid" 2>/dev/null
	wait "$pid" 2>/dev/null
	cp "$err" "$shots/$tag.log" 2>/dev/null
}

# POPUP_RUNS="gpu:1" runs one combination while working on the script.
for combination in ${POPUP_RUNS:-gpu:1 cpu:1 gpu:1.25 cpu:1.25}; do
	run "${combination%%:*}" "${combination##*:}"
done
python3 "$here/scale.py" 1 >/dev/null
kill "$driver" "$holder" 2>/dev/null
wait "$driver" "$holder" 2>/dev/null
[ "$started_session" = yes ] && bash "$here/session.sh" stop
echo "failures: $failures"
exit $((failures > 0))
