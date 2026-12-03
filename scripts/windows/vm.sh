#!/usr/bin/env bash
# Host helpers for the Windows 11 dev VM (WinDev2407Eval): `run` a command, `ps` a script, `put` a file,
# `get` a file, `shot` a screenshot. The guest password is the one agreed in the windows-dev-vm
# memory note; this script never changes it.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

set -euo pipefail
VM=${LINTEL_VM:-WinDev2407Eval}
USER_NAME=User
PASSWORD='WaypointVm-2026!'
PS='C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe'

case "${1:-}" in
run) shift; VBoxManage guestcontrol "$VM" run --username "$USER_NAME" --password "$PASSWORD" --exe 'C:\Windows\System32\cmd.exe' --wait-stdout --wait-stderr -- cmd.exe /c "$*" ;;
ps) shift; VBoxManage guestcontrol "$VM" run --username "$USER_NAME" --password "$PASSWORD" --exe "$PS" --wait-stdout --wait-stderr -- powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$@" ;;
put) VBoxManage guestcontrol "$VM" copyto --username "$USER_NAME" --password "$PASSWORD" --target-directory "$3" "$(realpath "$2")" ;;
get) VBoxManage guestcontrol "$VM" copyfrom --username "$USER_NAME" --password "$PASSWORD" --target-directory "$3" "$(realpath "$2")" ;;
steps) # run input steps in the interactive desktop through a one-shot scheduled task; prints the result
	shift
	printf '%s\n' "$@" >/tmp/lintel-steps.txt
	"$0" put /tmp/lintel-steps.txt 'C:\lintel\'
	"$0" put "$(dirname "$0")/task.cmd" 'C:\lintel\'
	"$0" run 'C:\lintel\task.cmd' >/dev/null
	for _ in $(seq 1 60); do
		state=$("$0" run 'schtasks /query /tn lintelinput /fo csv /nh' | tr -d '\r' | cut -d, -f3 | tr -d '"')
		[ "$state" = "Ready" ] && break
		sleep 1
	done
	"$0" run 'type C:\lintel\input.out' 2>/dev/null || true ;;
launch) # start the spike detached in the interactive session: launch LOG [ARGS...]
	shift
	{ printf '%s\n' "$1"; shift; printf '%s\n' "$*"; } >/tmp/lintel-launch.txt
	"$0" put /tmp/lintel-launch.txt 'C:\lintel\'
	"$0" put "$(dirname "$0")/launch-task.cmd" 'C:\lintel\'
	"$0" run 'C:\lintel\launch-task.cmd' >/dev/null ;;
shot) VBoxManage controlvm "$VM" screenshotpng "$2" ;;
*) echo "usage: vm.sh steps STEP... | launch LOG [ARGS] | run CMD | ps SCRIPT ARGS | put HOSTFILE GUESTDIR | get GUESTFILE HOSTDIR | shot PNG" >&2; exit 2 ;;
esac
