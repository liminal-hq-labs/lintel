#!/usr/bin/env bash
# Starts or stops the private headless mutter the shell's window tests run in.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# It has its own D-Bus session, Wayland socket and Xwayland, so tests never touch the desktop. The run folder is LINTEL_SHELL_RUN (default
# /tmp/lintel-shell-run), which keeps it apart from other packages' sessions. `start` writes `env` in
# the run folder; `source` it for the variables the tests need. `stop` kills only the PIDs `start`
# recorded.
#
# Why not a bare Xvfb: a bare X server has no window manager, and dragging, maximising and resizing
# an undecorated window all ask the window manager (_NET_WM_MOVERESIZE, _NET_WM_STATE). mutter 51
# has no X11 window manager mode, so the X server here is mutter's own Xwayland.

set -euo pipefail

RUN=${LINTEL_SHELL_RUN:-/tmp/lintel-shell-run}
ENV_FILE=$RUN/env
PIDS=$RUN/pids
PW_PID=$RUN/pw.pid
HELPER_PIDS=$RUN/helper.pids
SIZE=${LINTEL_SCREEN:-1600x1000}
SOCKET=lintel-shell-wl

case "${1:-}" in
start)
	mkdir -p "$RUN"
	chmod 700 "$RUN"
	rm -f "$RUN/$SOCKET" "$RUN/$SOCKET.lock" "$ENV_FILE" "$PIDS" "$PW_PID" "$RUN/mutter.log"
	# A private PipeWire first, so mutter's screen casts (the Wayland screenshots) stay out of the
	# user's own.
	env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$RUN" setsid pipewire >"$RUN/pipewire.log" 2>&1 &
	echo $! >"$PW_PID"
	sleep 1
	# The inner shell records its own PID, then becomes mutter, so the recorded PID is mutter's.
	env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$RUN" setsid dbus-run-session -- sh -c '
		echo "$DBUS_SESSION_BUS_ADDRESS" > '"$RUN"'/bus
		echo $$ > '"$PIDS"'
		exec mutter --headless --wayland --virtual-monitor '"$SIZE"' --wayland-display '"$SOCKET"'
	' >"$RUN/mutter.log" 2>&1 &
	for _ in $(seq 1 60); do
		if grep -q "Using public X11 display" "$RUN/mutter.log" 2>/dev/null && [ -S "$RUN/$SOCKET" ]; then break; fi
		sleep 0.25
	done
	display=$(sed -n 's/.*Using public X11 display \(:[0-9]*\).*/\1/p' "$RUN/mutter.log" | head -1)
	auth=$(ls -a "$RUN" | grep '^\.mutter-Xwaylandauth' | head -1)
	[ -n "$display" ] && [ -n "$auth" ] || { echo "mutter did not start; see $RUN/mutter.log" >&2; exit 1; }
	bus=$(cat "$RUN/bus")
	: >"$HELPER_PIDS"
	env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$RUN" DBUS_SESSION_BUS_ADDRESS="$bus" setsid wireplumber >"$RUN/wireplumber.log" 2>&1 &
	echo $! >>"$HELPER_PIDS"
	env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$RUN" DBUS_SESSION_BUS_ADDRESS="$bus" setsid /usr/lib/at-spi2-registryd --use-gnome-session >"$RUN/registryd.log" 2>&1 &
	echo $! >>"$HELPER_PIDS"
	cat >"$ENV_FILE" <<EOT
export XDG_RUNTIME_DIR=$RUN
export DBUS_SESSION_BUS_ADDRESS=$bus
export LINTEL_X11_DISPLAY=$display
export LINTEL_X11_AUTH=$RUN/$auth
export LINTEL_WAYLAND_DISPLAY=$SOCKET
EOT
	echo "started: X11 $display, Wayland $SOCKET, env in $ENV_FILE"
	;;
stop)
	rm -f "$ENV_FILE"
	if [ -f "$PIDS" ]; then
		kill "$(cat "$PIDS")" 2>/dev/null || true
		rm -f "$PIDS"
	fi
	if [ -f "$HELPER_PIDS" ]; then
		while read -r pid; do kill "$pid" 2>/dev/null || true; done <"$HELPER_PIDS"
		rm -f "$HELPER_PIDS"
	fi
	if [ -f "$PW_PID" ]; then
		kill "$(cat "$PW_PID")" 2>/dev/null || true
		rm -f "$PW_PID"
	fi
	;;
*)
	echo "usage: $0 start|stop" >&2
	exit 2
	;;
esac
