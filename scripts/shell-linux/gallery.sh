#!/usr/bin/env bash
# The gallery on the real shell, with real input: every page, every switcher, and the evidence frames.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Runs the gallery binary in a private headless mutter's Xwayland (see session.sh and x11.sh), takes a
# screenshot of each page in each theme, locale, scale and renderer, and drives the pointer and the
# keyboard through the toasts, the dialogs, the menus and the switchers. Prints PASS or FAIL for each
# check and exits 1 on any FAIL.
# Usage: gallery.sh PATH_TO_GALLERY [SCREENSHOT_DIR]
# Needs the tools x11.sh needs: mutter, xdotool, import (ImageMagick), python3 with dbus and gi, and
# pipewire. The screen is 2000 by 1400 so a window at 200% (1760 by 1200) fits.

set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
gallery=$(readlink -f "${1:?path to the gallery binary}")
shots=${2:-}
export LINTEL_SHELL_RUN=${LINTEL_SHELL_RUN:-/tmp/lintel-shell-run}
if [ ! -f "$LINTEL_SHELL_RUN/env" ]; then
	LINTEL_SCREEN=${LINTEL_SCREEN:-2000x1400} bash "$here/session.sh" start || exit 1
	started_session=yes
fi
# shellcheck disable=SC1091
source "$LINTEL_SHELL_RUN/env"
export DISPLAY=$LINTEL_X11_DISPLAY XAUTHORITY=$LINTEL_X11_AUTH
unset WAYLAND_DISPLAY
export WINIT_UNIX_BACKEND=x11 LINTEL_SHELL_LOG=1
err=$LINTEL_SHELL_RUN/gallery.err
scratch=$LINTEL_SHELL_RUN/gallery-shots
mkdir -p "$scratch"
[ -n "$shots" ] && mkdir -p "$shots"

failures=0
check() { # name, "yes" or "no"
	if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi
}
drive() { timeout 90 python3 "$here/drive.py"; }
windows() { xdotool search --class lintel-gallery 2>/dev/null | sort -n; }
geometry() { # window id -> "x y w h"
	xdotool getwindowgeometry "$1" | awk '/Position/ {split($2,p,","); x=p[1]; y=p[2]} /Geometry/ {split($2,s,"x"); print x, y, s[1], s[2]}'
}
shot() { # name [window]: into the scratch folder, and the evidence folder if there is one
	local name=$1 target=${2:-$win}
	mkdir -p "$(dirname "$scratch/$name.png")"
	import -window "$target" "$scratch/$name.png"
	if [ -n "$shots" ]; then
		mkdir -p "$(dirname "$shots/$name.png")"
		cp "$scratch/$name.png" "$shots/$name.png"
	fi
	return 0
}
# Every process of this binary, by exact PID, so only this script's own windows are closed.
mine() { pgrep -f "^$gallery( |$)" || true; }
stop_all() {
	local pid
	for pid in $(mine); do kill "$pid" 2>/dev/null; done
	sleep 0.5
}
start() { # args...: starts the gallery, sets $win and $xp $yp $wp $hp
	stop_all
	"$gallery" "$@" >"$LINTEL_SHELL_RUN/gallery.out" 2>"$err" &
	for _ in $(seq 1 40); do
		win=$(windows | head -1)
		[ -n "$win" ] && break
		sleep 0.25
	done
	[ -n "$win" ] || { echo "FAIL  no window appeared for: $*"; failures=$((failures + 1)); return 1; }
	sleep 1.5
	xdotool windowactivate "$win" 2>/dev/null
	# The pointer goes to a corner no window covers, so no control shows a hover it was not given.
	printf 'goto 1990 1390\nsleep 0.3\n' | drive
	sleep 0.5
	read -r xp yp wp hp <<<"$(geometry "$win")"
}
click_at() { # x y (window coordinates, logical pixels at 100%)
	printf 'goto %s %s\nmove 3 0\nmove -3 0\nsleep 0.5\nclick\nsleep 0.8\n' $((xp + $1)) $((yp + $2)) | drive
}
right_click_at() {
	printf 'goto %s %s\nmove 3 0\nmove -3 0\nsleep 0.5\nrightclick\nsleep 0.8\n' $((xp + $1)) $((yp + $2)) | drive
}
keys() { # key names...
	local script='' key
	for key in "$@"; do script+="key $key"$'\n'"sleep 0.35"$'\n'; done
	printf '%s' "$script" | drive
}
differs() { cmp -s "$scratch/$1.png" "$scratch/$2.png" && echo no || echo yes; }
brightness() { # image x y -> 0..255 average of the channels
	magick "$1" -format '%[fx:int(255*(p{'"$2,$3"'}.r+p{'"$2,$3"'}.g+p{'"$2,$3"'}.b)/3)]' info:
}

pages=(chrome forms menus lists progress toasts dialogs)

# --- Every page, at 100% in the default theme and locale -------------------------------------
for page in "${pages[@]}"; do
	start --page "$page" || continue
	check "$page: the window opens at 880 by 600" "$([ "$wp" = 880 ] && [ "$hp" = 600 ] && echo yes || echo no)"
	shot "pages/$page"
done

# --- Themes, locales, scale and renderer ------------------------------------------------------
for theme in afterglow-dark afterglow-light afterglow-classic; do
	start --page forms --theme "$theme" && shot "themes/forms-$theme"
	start --page lists --theme "$theme" && shot "themes/lists-$theme"
done
for locale in en-XA ar-XB ar; do
	for page in forms lists dialogs; do
		start --page "$page" --locale "$locale" && shot "locales/$page-$locale"
	done
done
start --page forms --scale 200 && {
	check "scale 200%: the window is 1760 by 1200 pixels" "$([ "$wp" = 1760 ] && [ "$hp" = 1200 ] && echo yes || echo no)"
	shot "scales/forms-200"
}
start --page lists --scale 150 && {
	check "scale 150%: the window is 1320 by 900 pixels" "$([ "$wp" = 1320 ] && [ "$hp" = 900 ] && echo yes || echo no)"
	shot "scales/lists-150"
}
for renderer in cpu gpu auto; do
	start --page progress --renderer "$renderer" && {
		sleep 1
		shot "renderers/progress-$renderer"
		line=$(grep -m1 'presenter:' "$err" || echo none)
		echo "      $renderer: $line"
		check "renderer $renderer: the shell names its presenter" "$([ "$line" != none ] && echo yes || echo no)"
	}
done

# --- The sidebar: a click shows another page --------------------------------------------------
start --page chrome && {
	shot "flows/sidebar-before"
	click_at 100 191 # Menus
	shot "flows/sidebar-menus"
	check "a click on a page in the sidebar changes the page" "$(differs flows/sidebar-before flows/sidebar-menus)"
}

# --- A live control: the checkbox on the forms page -------------------------------------------
start --page forms && {
	shot "flows/forms-before"
	click_at 560 271 # the first checkbox, ticked
	shot "flows/forms-unticked"
	check "a click on the checkbox changes it" "$(differs flows/forms-before flows/forms-unticked)"
}

# --- Toasts -----------------------------------------------------------------------------------
start --page toasts && {
	click_at 291 260 # Information
	click_at 393 260 # Success
	click_at 486 260 # Warning
	shot "flows/toasts-three"
	click_at 567 260 # Error
	shot "flows/toasts-error"
	check "toasts appear over the page" "$(differs pages/toasts flows/toasts-three)"
	sleep 9
	shot "flows/toasts-after-9s"
	check "the information, success and warning toasts go by themselves; the error stays" "$(differs flows/toasts-error flows/toasts-after-9s)"
}

# --- Dialogs ----------------------------------------------------------------------------------
start --page dialogs && {
	click_at 408 279 # Confirm
	count=$(windows | wc -l)
	check "the Confirm button opens a second window" "$([ "$count" = 2 ] && echo yes || echo no)"
	dialog=$(windows | tail -1)
	shot "flows/dialog-confirm-window" "$dialog"
	shot "flows/dialog-confirm-parent" "$win"
	click_at 504 279 # the parent ignores a click while the dialog is open
	check "the parent ignores a click while the dialog is open" "$([ "$(windows | wc -l)" = 2 ] && echo yes || echo no)"
	keys Escape
	check "Escape closes the dialog" "$([ "$(windows | wc -l)" = 1 ] && echo yes || echo no)"
	sleep 0.5
	shot "flows/dialog-answered"
	check "the page shows how the dialog was answered" "$(differs pages/dialogs flows/dialog-answered)"
	click_at 504 279 # Delete: a destructive confirmation
	dialog=$(windows | tail -1)
	shot "flows/dialog-danger-window" "$dialog"
	keys Escape
	click_at 594 279 # About
	dialog=$(windows | tail -1)
	shot "flows/dialog-about-window" "$dialog"
	keys Escape
}

# --- The menu bar and the switchers -----------------------------------------------------------
start --page forms && {
	click_at 64 58 # View
	shot "flows/menu-view"
	check "a click on View opens its menu" "$(differs pages/forms flows/menu-view)"
	keys Down Right
	shot "flows/menu-view-theme"
	keys Escape Escape
}
start --page forms && {
	before=$(brightness "$scratch/pages/forms.png" 600 300)
	click_at 64 58
	keys Down Right Down Down Return # View > Theme > Afterglow light
	sleep 4
	count=$(windows | wc -l)
	check "choosing a theme leaves one gallery window (the old one closed, the new one opened)" "$([ "$count" = 1 ] && echo yes || echo no)"
	win=$(windows | head -1)
	if [ -n "$win" ]; then
		read -r xp yp wp hp <<<"$(geometry "$win")"
		xdotool windowactivate "$win" 2>/dev/null
		sleep 1
		shot "flows/switch-to-light"
		after=$(brightness "$scratch/flows/switch-to-light.png" 600 300)
		check "the new window is in the light theme (page ground $before -> $after)" "$([ "$after" -gt $((before + 100)) ] && echo yes || echo no)"
	fi
}
start --page forms && {
	click_at 64 58
	keys Down Down Right Down Down Return # View > Language > en-XA
	sleep 4
	win=$(windows | head -1)
	if [ -n "$win" ]; then
		xdotool windowactivate "$win" 2>/dev/null
		sleep 1
		shot "flows/switch-to-en-xa"
		check "choosing a language starts the gallery in it" "$(differs pages/forms flows/switch-to-en-xa)"
	fi
}

# --- The context menu -------------------------------------------------------------------------
start --page menus && {
	right_click_at 500 520
	shot "flows/context-menu"
	check "a right click on the card opens the context menu" "$(differs pages/menus flows/context-menu)"
	keys Escape
}

# --- The pretend build ------------------------------------------------------------------------
start --page progress && {
	click_at 320 528 # Start a pretend build
	sleep 1.2
	shot "flows/build-running"
	sleep 4.5
	shot "flows/build-done"
	check "the pretend build moves the bar and the log" "$(differs pages/progress flows/build-done)"
}

stop_all
[ "${started_session:-no}" = yes ] && bash "$here/session.sh" stop
if [ "$failures" -eq 0 ]; then echo "gallery: all checks passed"; else echo "gallery: $failures check(s) failed"; exit 1; fi
