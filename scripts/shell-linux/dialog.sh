#!/usr/bin/env bash
# Modal dialogs on X11: opening, keys, focus, and a parent that ignores input, with real input.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Runs the `dialogs` example in a private headless mutter's Xwayland and sends pointer and key input
# through mutter's RemoteDesktop interface (see x11.sh).
# Usage: dialog.sh PATH_TO_DIALOGS_EXAMPLE [SCREENSHOT_DIR]
# The example's four buttons are 140 by 36 at (20, 48), 12 apart: Confirm, Danger, About, Close.

set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
example=${1:?path to the dialogs example}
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
out=$LINTEL_SHELL_RUN/dialogs.out
err=$LINTEL_SHELL_RUN/dialogs.err

failures=0
check() { # name, "yes" or "no"
	if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi
}
drive() { python3 "$here/drive.py"; }
geometry() { # window id -> "x y w h"
	xdotool getwindowgeometry "$1" | awk '/Position/ {split($2,p,","); x=p[1]; y=p[2]} /Geometry/ {split($2,s,"x"); print x, y, s[1], s[2]}'
}
shot() { [ -n "$shots" ] && import -window "${2:-$win}" "$shots/$1.png"; }
windows() { xdotool search --class lintel-dialogs | sort -n; }
count() { windows | wc -l; }
lines() { grep -c "$1" "$out"; }
# The button at index N (0 Confirm, 1 Danger, 2 About, 3 Close) of the parent, as pointer commands.
press_parent() {
	read -r xp yp _ _ <<<"$(geometry "$win")"
	printf 'goto %s %s\nmove 3 0\nmove -3 0\nsleep 0.4\nclick\nsleep 1.5\n' $((xp + 20 + 70 + $1 * 152)) $((yp + 66)) | drive
}

(ulimit -v 8000000; exec "$example" >"$out" 2>"$err") &
pid=$!
sleep 3
win=$(windows | head -1)
[ -n "$win" ] || { echo "FAIL  no window appeared"; kill "$pid" 2>/dev/null; exit 1; }
read -r xp yp wp hp <<<"$(geometry "$win")"
echo "parent: $xp,$yp ${wp}x${hp}"
shot 01-parent

# A confirmation: opens centred, a dialog-type window, the default button focused.
press_parent 0
check "the Confirm button opens a second window" "$([ "$(count)" = 2 ] && echo yes || echo no)"
dialog=$(windows | tail -1)
read -r xd yd wd hd <<<"$(geometry "$dialog")"
echo "dialog: $xd,$yd ${wd}x${hd}"
check "the dialog is 420 by 220 logical pixels" "$([ "$wd" = 420 ] && [ "$hd" = 220 ] && echo yes || echo no)"
dx=$(( (xd + wd / 2) - (xp + wp / 2) )); dy=$(( (yd + hd / 2) - (yp + hp / 2) ))
check "the dialog is centred over its parent (within 2 px)" "$([ "${dx#-}" -le 2 ] && [ "${dy#-}" -le 2 ] && echo yes || echo no)"
check "the dialog is a dialog-type window" "$(grep -q DIALOG <<<"$(xprop -id "$dialog" _NET_WM_WINDOW_TYPE)" && echo yes || echo no)"
shot 02-confirm "$dialog"
shot 02-confirm-parent

# The parent ignores the pointer while the dialog is open: pressing its Danger button opens nothing.
press_parent 1
check "the parent ignores a click while the modal dialog is open" "$([ "$(count)" = 2 ] && [ "$(lines 'open: danger')" = 0 ] && echo yes || echo no)"
# ...and keys: the dialog has the focus, so a key goes to it, not the parent.
printf 'key Tab\nsleep 0.3\nkey Tab\nsleep 0.3\n' | drive
check "Tab keeps the dialog open and the parent shut" "$([ "$(count)" = 2 ] && echo yes || echo no)"
shot 03-tabbed "$dialog"

# Escape dismisses.
printf 'key Escape\nsleep 1\n' | drive
check "Escape closes the dialog" "$([ "$(count)" = 1 ] && echo yes || echo no)"
check "Escape answers Dismissed" "$(grep -q 'answer: confirm Dismissed' "$out" && echo yes || echo no)"

# The default button has the focus when the dialog opens: Enter alone presses it.
press_parent 0
printf 'key Return\nsleep 1\n' | drive
check "Enter presses the default button of a confirmation" "$(grep -q 'answer: confirm Button(3)' "$out" && [ "$(count)" = 1 ] && echo yes || echo no)"

# A destructive confirmation: Enter takes Cancel.
press_parent 1
dialog=$(windows | tail -1)
shot 04-danger "$dialog"
printf 'key Return\nsleep 1\n' | drive
check "Enter on a destructive confirmation presses Cancel" "$(grep -q 'answer: danger Button(2)' "$out" && [ "$(count)" = 1 ] && echo yes || echo no)"

# Tab then Enter presses the next button along: from Cancel, the red one.
press_parent 1
printf 'key Tab\nsleep 0.3\nkey Return\nsleep 1\n' | drive
check "Tab moves the focus to the action button and Enter presses it" "$(grep -q 'answer: danger Button(3)' "$out" && [ "$(count)" = 1 ] && echo yes || echo no)"

# The title bar's Close button dismisses. It is at the dialog's top right (22 px in, 20 down).
press_parent 0
dialog=$(windows | tail -1)
read -r xd yd wd hd <<<"$(geometry "$dialog")"
printf 'goto %s %s\nclick\nsleep 1\n' $((xd + wd - 22)) $((yd + 20)) | drive
check "the title bar's Close button dismisses the dialog" "$([ "$(count)" = 1 ] && [ "$(lines 'answer: confirm Dismissed')" = 2 ] && echo yes || echo no)"

# Clicking a dialog button answers with it: Cancel at the dialog's bottom right, second from the end.
press_parent 0
dialog=$(windows | tail -1)
read -r xd yd wd hd <<<"$(geometry "$dialog")"
printf 'goto %s %s\nclick\nsleep 1\n' $((xd + wd - 20 - 88 - 8 - 40)) $((yd + hd - 20 - 18)) | drive
check "clicking Cancel answers with Cancel" "$(grep -q 'answer: confirm Button(2)' "$out" && [ "$(count)" = 1 ] && echo yes || echo no)"

# The About dialog, at the Studio's size.
press_parent 2
dialog=$(windows | tail -1)
read -r xd yd wd hd <<<"$(geometry "$dialog")"
check "the About dialog is 440 by 300" "$([ "$wd" = 440 ] && [ "$hd" = 300 ] && echo yes || echo no)"
shot 05-about "$dialog"
printf 'key Return\nsleep 1\n' | drive
check "Enter presses OK in the About dialog" "$(grep -q 'answer: about Button(1)' "$out" && [ "$(count)" = 1 ] && echo yes || echo no)"

# The parent takes input again: its Close button ends the app.
press_parent 3
sleep 1
check "the parent takes input again after the dialogs close (Close ends the app)" "$(kill -0 "$pid" 2>/dev/null && echo no || echo yes)"
kill -0 "$pid" 2>/dev/null && kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
[ "$started_session" = yes ] && bash "$here/session.sh" stop
echo "failures: $failures"
exit $((failures > 0))
