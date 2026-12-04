#!/usr/bin/env bash
# System appearance changes reaching a real window: scheme, accent, motion, text scale and buttons.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Starts `fake-portal.py` (the XDG desktop portal's Settings interface, on the private test session
# bus) and the probe, then changes the portal's values one by one the way a desktop does and
# checks that the shell reads them at start, tells the app of each change once, and that the
# window follows: the theme switches between dark and light, the title bar's window buttons move,
# and the text grows.
# Usage: appearance.sh PATH_TO_PROBE_EXAMPLE [SCREENSHOT_DIR]
# Needs the tools x11.sh needs. Prints PASS or FAIL for each check and exits 1 on any FAIL.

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
out=$LINTEL_SHELL_RUN/appearance.out
err=$LINTEL_SHELL_RUN/appearance.err
fifo=$LINTEL_SHELL_RUN/portal.fifo
failures=0
check() { # name, "yes" or "no"
	if [ "$2" = "yes" ]; then echo "PASS  $1"; else echo "FAIL  $1"; failures=$((failures + 1)); fi
}
lines() { grep -c '^appearance:' "$out"; }
last() { grep '^appearance:' "$out" | tail -1; }
shot() { [ -n "$shots" ] && import -window "$win" "$shots/$1.png"; import -window "$win" "$LINTEL_SHELL_RUN/$1.png"; }
say() { echo "$1" >&7; sleep "${2:-1.2}"; }
luminance() { # image x y -> 0..255 average of the pixel
	magick "$1" -format '%[fx:int(255*(p{'"$2,$3"'}.r+p{'"$2,$3"'}.g+p{'"$2,$3"'}.b)/3)]' info:
}

rm -f "$fifo"
mkfifo "$fifo"
python3 "$here/fake-portal.py" <"$fifo" >"$LINTEL_SHELL_RUN/portal.out" 2>&1 &
portal_pid=$!
exec 7>"$fifo"
for _ in $(seq 1 50); do grep -q '^ready' "$LINTEL_SHELL_RUN/portal.out" && break; sleep 0.1; done
check "the fake portal owns the portal's name" "$(grep -q '^ready' "$LINTEL_SHELL_RUN/portal.out" && echo yes || echo no)"

(ulimit -v 6000000; exec "$probe" --renderer cpu >"$out" 2>"$err") &
pid=$!
sleep 3
win=$(xdotool search --class lintel-probe | sort -n | head -1)
[ -n "$win" ] || { echo "FAIL  no window appeared"; kill "$pid" "$portal_pid" 2>/dev/null; exit 1; }

# 1. What the shell read at start.
echo "start: $(last)"
check "the shell read the portal at start: light scheme and the default button layout" "$(last | grep -q 'scheme=Some(Light).*layout=Some(Gnome("appmenu:minimize,maximize,close"))' && echo yes || echo no)"
check "the app was told once" "$([ "$(lines)" = 1 ] && echo yes || echo no)"
shot 01-light-controls-right
light=$(luminance "$LINTEL_SHELL_RUN/01-light-controls-right.png" 600 300)
check "the window starts in the light theme (ground luminance $light)" "$([ "$light" -gt 200 ] && echo yes || echo no)"

# 2. Dark scheme and a new accent.
say "scheme dark"
say "accent 230 45 66"
echo "dark: $(last)"
check "a changed scheme reaches the app" "$(last | grep -q 'scheme=Some(Dark)' && echo yes || echo no)"
check "a changed accent reaches the app" "$(last | grep -q 'accent=Some(\[230, 45, 66\])' && echo yes || echo no)"
shot 02-dark
dark=$(luminance "$LINTEL_SHELL_RUN/02-dark.png" 600 300)
check "the window followed the system to the dark theme (ground luminance $dark)" "$([ "$dark" -lt 80 ] && echo yes || echo no)"

# 3. The window buttons move to the left.
before=$(lines)
say "layout close,minimize,maximize:"
echo "layout: $(last)"
check "a changed button layout reaches the app" "$(last | grep -q 'layout=Some(Gnome("close,minimize,maximize:"))' && echo yes || echo no)"
check "one change was one notification" "$([ "$(lines)" = $((before + 1)) ] && echo yes || echo no)"
shot 03-controls-left
# The close button's circle is dark-grey on the right at x 938 before; on the left it is near x 22.
left=$(luminance "$LINTEL_SHELL_RUN/03-controls-left.png" 22 20)
right_before=$(luminance "$LINTEL_SHELL_RUN/02-dark.png" 938 20)
right_after=$(luminance "$LINTEL_SHELL_RUN/03-controls-left.png" 938 20)
bar=$(luminance "$LINTEL_SHELL_RUN/03-controls-left.png" 600 20)
check "the window buttons moved: the right end is plain bar now (luminance $right_before to $right_after, bar $bar)" "$([ "$right_before" != "$right_after" ] && [ "${right_after#-}" -eq "$bar" ] && echo yes || echo no)"

# 4. Text scale, reduced motion and contrast.
say "scale 1.5"
check "a changed text scale reaches the app" "$(last | grep -q 'text_scale=1.5' && echo yes || echo no)"
shot 04-text-scale
say "motion reduced"
check "reduced motion reaches the app" "$(last | grep -q 'reduced_motion=true' && echo yes || echo no)"
say "contrast more"
check "more contrast reaches the app" "$(last | grep -q 'high_contrast=true' && echo yes || echo no)"
say "dblclick minimize"
check "a changed title bar action reaches the app" "$(last | grep -q 'double_click: "minimize"' && echo yes || echo no)"

# 5. A repeated value is not a change.
before=$(lines)
say "scheme dark"
check "setting the same scheme again tells the app nothing" "$([ "$(lines)" = "$before" ] && echo yes || echo no)"
check "the app is still running" "$(kill -0 "$pid" 2>/dev/null && echo yes || echo no)"

kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
echo quit >&7
exec 7>&-
wait "$portal_pid" 2>/dev/null
rm -f "$fifo"
[ "$started_session" = yes ] && bash "$here/session.sh" stop
echo "failures: $failures"
exit $((failures > 0))
