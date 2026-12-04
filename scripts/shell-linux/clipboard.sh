#!/usr/bin/env bash
# The Linux shell's Wayland clipboard against a second client, in the private headless mutter.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Why it keeps one input session open: `drive.py` ends its RemoteDesktop session when it exits,
# which removes the seat's keyboard, and a clipboard (and `wl-copy` or `wl-paste`, which say "This
# seat has no keyboard") needs one. So this script feeds a single long-lived drive.py through a
# fifo. It never touches the real session: only the private mutter's socket is used.
# Usage: clipboard.sh PATH_TO_PROBE_EXAMPLE [LOG_FILE]   (needs wl-clipboard)

set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
probe=${1:?path to the probe example}
log=${2:-/dev/null}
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
out=$LINTEL_SHELL_RUN/clip.out
err=$LINTEL_SHELL_RUN/clip.err
fifo=$LINTEL_SHELL_RUN/clip.fifo
failures=0
say() { echo "$*" | tee -a "$log"; }
check() {
	if [ "$2" = "yes" ]; then say "PASS  $1"; else say "FAIL  $1"; failures=$((failures + 1)); fi
}

rm -f "$fifo"
mkfifo "$fifo"
# A writer that stays open, so drive.py does not see the end of its input between our commands.
sleep 600 >"$fifo" &
holder=$!
python3 "$here/drive.py" <"$fifo" >"$LINTEL_SHELL_RUN/clip.drive" 2>&1 &
driver=$!
send() { printf '%b' "$1" >"$fifo"; }
sleep 2

(ulimit -v 8000000; LINTEL_CLIPBOARD=${LINTEL_CLIPBOARD:-} exec "$probe" >"$out" 2>"$err") &
pid=$!
sleep 4
check "the clipboard path is Wayland on a Wayland window" "$(grep -q 'clipboard path: Wayland' "$err" && echo yes || echo no)"

# 1. Copy from Lintel, paste in a second client.
send 'goto 556 304\nclick\nsleep 0.3\ntype Hi\nsleep 0.3\nkeydown Control_L\nkey c\nkeyup Control_L\nsleep 1\n'
sleep 3
check "Ctrl+C in Lintel, wl-paste in a second client reads it" "$([ "$(timeout 5 wl-paste -n 2>/dev/null)" = "Hi" ] && echo yes || echo no)"

# 2. Paste back into Lintel from its own copy.
send 'keydown Control_L\nkey v\nkeyup Control_L\nsleep 1\n'
sleep 2.5
check "Ctrl+V in Lintel reads its own copy (HiHi)" "$(grep -q 'field="HiHi"' "$out" && echo yes || echo no)"

# 3. Copy in a second client, paste in Lintel.
printf 'FromWl' | timeout 5 wl-copy >/dev/null 2>&1
sleep 1
send 'goto 556 304\nclick\nsleep 0.5\nkeydown Control_L\nkey v\nkeyup Control_L\nsleep 1\n'
sleep 4
check "wl-copy in a second client, Ctrl+V in Lintel reads it" "$(grep -q 'field="HiHiFromWl"' "$out" && echo yes || echo no)"

# 4. A second client replaces Lintel's selection after Lintel set it; Lintel must read the new text.
send 'keydown Control_L\nkey c\nkeyup Control_L\nsleep 1\n'
sleep 2.5
printf 'Newer' | timeout 5 wl-copy >/dev/null 2>&1
sleep 1
send 'keydown Control_L\nkey v\nkeyup Control_L\nsleep 1\n'
sleep 2.5
check "a second client taking the selection over wins over Lintel's remembered copy" "$(grep -q 'field="HiHiFromWlNewer"' "$out" && echo yes || echo no)"

say "--- clipboard lines from the shell log"
grep "clipboard" "$err" | tee -a "$log"
say "--- field states"
grep "^state:" "$out" | tail -4 | tee -a "$log"

kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
kill "$driver" "$holder" 2>/dev/null
wait "$driver" "$holder" 2>/dev/null
rm -f "$fifo"
[ "$started_session" = yes ] && bash "$here/session.sh" stop
say "failures: $failures"
exit $((failures > 0))
