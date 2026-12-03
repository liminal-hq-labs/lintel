# Reports the state of the dialogs example's windows: whether each is enabled, who owns it, and
# whether it is visible.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: powershell -File dialogs-check.ps1 "Lintel dialogs" "Replace file?"
# With no arguments it reads the titles, one per line, from C:\lintel\titles.txt (guestcontrol
# loses the quotes around an argument with a space).
# Prints one line per title: `window "<title>": found, enabled=True, visible=True, owner="<title>"`.
# Run it through the interactive session (`vm.sh steps`' scheduled task) if `vm.sh ps` cannot see
# the window.

param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Titles)

Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Probe {
	[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
	[DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr hwnd);
	[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
	[DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr hwnd, uint command);
	[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int count);
	[DllImport("user32.dll")] public static extern uint GetWindowLong(IntPtr hwnd, int index);
}
'@

if (-not $Titles) { $Titles = @(Get-Content -Path 'C:\lintel\titles.txt') }
$GW_OWNER = 4
foreach ($title in $Titles) {
	$hwnd = [Probe]::FindWindow('Window Class', $title)
	if ($hwnd -eq [IntPtr]::Zero) { "window `"$title`": not found"; continue }
	$owner = [Probe]::GetWindow($hwnd, $GW_OWNER)
	$ownerTitle = ''
	if ($owner -ne [IntPtr]::Zero) {
		$text = New-Object System.Text.StringBuilder 256
		[void][Probe]::GetWindowText($owner, $text, 256)
		$ownerTitle = $text.ToString()
	}
	$style = [Probe]::GetWindowLong($hwnd, -16)
	$disabled = ($style -band 0x08000000) -ne 0
	"window `"$title`": found, enabled=$([Probe]::IsWindowEnabled($hwnd)), ws_disabled=$disabled, visible=$([Probe]::IsWindowVisible($hwnd)), owner=`"$ownerTitle`""
}
