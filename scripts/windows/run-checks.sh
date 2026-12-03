#!/usr/bin/env bash
# Runs the Windows shell checks in the Windows 11 VM and writes screenshots and logs to a folder.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Expects the VM running and signed in, with C:\lintel holding the harness EXE and these scripts
# (`vm.sh put`). Build the EXE on the host first: in scripts/windows/harness, run
# `cargo xwin build --release --target x86_64-pc-windows-msvc`. Only the EXE and scripts go into the
# guest. Every window is started through the interactive session and stopped by its own PID.
#
# Usage: run-checks.sh OUTDIR

set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
V="$HERE/vm.sh"
OUT=${1:?output folder}
mkdir -p "$OUT"
NOTES="$OUT/results.txt"
: >"$NOTES"

note() { echo "$*" | tee -a "$NOTES"; }
shot() { "$V" shot "$OUT/$1.png"; }
rect() { "$V" steps "rect" | tr -d '\r' | awk '/^rect/ {print $2, $3, $4, $5}'; }
pid_of() { "$V" run 'tasklist | findstr lintel-windows' | tr -d '\r' | awk '/lintel-windows/ {print $2; exit}'; }
stop() { local pid; pid=$(pid_of || true); [ -n "$pid" ] && "$V" run "taskkill /PID $pid /F" >/dev/null || true; }
start() {
	stop; sleep 1; "$V" launch "$1.log"
	for _ in $(seq 1 30); do [ -n "$(pid_of || true)" ] && break; sleep 1; done
	sleep 5; "$V" steps "focus" "wait 300" "movewin 600 400" "click" "wait 400" >/dev/null
}
# The VM's injected pointer sometimes drops a press, so a pointer action is retried until the window
# rectangle changes (up to 4 times); the attempt count is recorded.
attempt() {
	local label=$1; shift
	local before after n
	before=$(rect)
	for n in 1 2 3 4; do
		"$V" steps "focus" "wait 300" "$@" >/dev/null
		after=$(rect)
		[ "$after" != "$before" ] && { note "$label: changed after $n attempt(s): $before -> $after"; return 0; }
	done
	note "$label: NO CHANGE after 4 attempts"
}

"$V" steps "theme light" "textscale 100" "motion on" "accent 0078d4" >/dev/null
start run
shot 01-restored
note "restored rect: $(rect)"
"$V" run 'type C:\lintel\run.log' | tr -d '\r' | grep '^harness:' | head -4 | tee -a "$NOTES"

# Hit test answers, sent as WM_NCHITTEST (no pointer injection involved): 2 caption, 9 maximise button,
# 10 to 17 the resize edges and corners, 1 client.
"$V" steps "hit -2 300" "hit -1 300" "hit 0 300" "hit 400 0" "hit 400 -1" "hit 0 0" "hit -1 0" "hit 0 -1" "hit -1 -1" "hit 600 60" "hit -100 40" "hit 700 300" | tr -d '\r' | tee -a "$NOTES" >"$OUT/hit-test.txt"

# Native caption: double click maximises and restores.
"$V" steps "focus" "wait 300" "movewin 300 20" "dblclick" "wait 1500" >/dev/null
shot 02-maximised-by-double-click; note "after double click: $(rect)"
"$V" steps "movewin 300 20" "dblclick" "wait 1500" >/dev/null
shot 03-restored-by-double-click; note "after second double click: $(rect)"

# Drag the title bar, resize from the right edge, then snap to the left screen edge.
read -r L T R B < <(rect)
attempt "title drag" "drag $((L + 700)) $((T + 20)) $((L + 900)) $((T + 120))" "wait 800"
shot 04-after-title-drag
read -r L T R B < <(rect)
attempt "right-edge resize" "drag $((R - 4)) $(((T + B) / 2)) $((R - 304)) $(((T + B) / 2))" "wait 800"
shot 05-after-right-edge-resize
read -r L T R B < <(rect)
attempt "edge snap" "drag $((L + 600)) $((T + 20)) 2 700" "wait 1500"
shot 07-aero-snap-left-edge

# Win+arrow, on a fresh window so no snap state is left over.
start winkeys
for chord in "LWIN UP" "LWIN DOWN" "LWIN LEFT" "LWIN RIGHT"; do
	"$V" steps "focus" "wait 500" "chord $chord" "wait 2500" >/dev/null
	note "$chord: $(rect)"
	case "$chord" in "LWIN UP") shot 08-win-up-maximised ;; "LWIN DOWN") shot 09-win-down-restored ;; "LWIN LEFT") shot 10a-win-left-snapped ;; *) shot 10-win-right-snapped ;; esac
done

# Snap layouts flyout, then a zone.
start snap
"$V" steps "focus" "wait 300" "movewin -120 30" "wait 200" "movewin -68 30" "wait 2000" >/dev/null
shot 11-snap-layouts-flyout
attempt "snap zone" "movewin -120 30" "wait 200" "movewin -68 30" "wait 2000" "move 1480 190" "wait 400" "move 1405 220" "wait 600" "click" "wait 1800"
shot 12-snap-zone-chosen

# The three buttons.
start buttons
attempt "maximise button" "movewin -120 20" "wait 300" "movewin -69 20" "wait 400" "click" "wait 1500"
shot 13-maximise-button
attempt "restore button" "movewin -120 20" "wait 300" "movewin -69 20" "wait 400" "click" "wait 1500"
shot 14-restore-button
attempt "minimise button" "movewin -150 20" "wait 300" "movewin -115 20" "wait 400" "click" "wait 1800"
shot 15-minimise-button
start close
for n in 1 2 3 4; do
	"$V" steps "focus" "movewin -60 20" "wait 300" "movewin -23 20" "wait 400" "click" "wait 1500" >/dev/null
	[ -z "$(pid_of || true)" ] && { note "close button: process exited after $n attempt(s)"; break; }
done
[ -n "$(pid_of || true)" ] && note "close button: STILL RUNNING"

# System appearance changes while the app runs.
start appearance
"$V" steps "focus" "wait 500" "theme dark" "wait 1500" >/dev/null; shot 20-dark-theme
"$V" steps "textscale 150" "wait 1500" "motion off" "wait 1500" "accent 2e8b57" "wait 1500" >/dev/null
shot 21-text-scale-reduced-motion-accent
"$V" run 'type C:\lintel\appearance.log' | tr -d '\r' | grep 'appearance' | tee -a "$NOTES" >"$OUT/appearance-changes.txt"
"$V" steps "theme light" "textscale 100" "motion on" "accent 0078d4" >/dev/null

# UI Automation: the tree against the golden, then a screen reader's Invoke on a button.
start uia
"$V" ps 'C:\lintel\uia-dump.ps1' | tr -d '\r' >"$OUT/uia-tree.txt"
if diff -u "$HERE/uia-golden.txt" "$OUT/uia-tree.txt" >"$OUT/uia.diff"; then note "uia tree: matches the golden"; else note "uia tree: DIFFERS (see uia.diff)"; fi
"$V" ps 'C:\lintel\uia-invoke.ps1' | tr -d '\r' | tee -a "$NOTES"
"$V" ps 'C:\lintel\uia-dump.ps1' | tr -d '\r' | grep Pressed | tee -a "$NOTES"
stop
