# Drives the mouse and keyboard in the guest's interactive session through SendInput-style
# mouse_event and keybd_event calls, from a small script of steps. Used for the title bar,
# snap and resize checks.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Steps, separated by commas: move X Y | click | dblclick | down | up | drag X1 Y1 X2 Y2 |
# hit DX DY (the answer to WM_NCHITTEST at physical pixels from the window's left and top; negative counts from the right and bottom, -1 is the last pixel) | style (window style bits) | theme dark|light | textscale PERCENT | accent RRGGBB | motion on|off (change a system setting and broadcast it) |
# at X Y (class of the window under that point) | movewin DX DY (logical px from the window's top-left; negative DX counts from the right edge) | wait MS | key NAME | chord MOD KEY | rect (prints the harness window rectangle) | pos (prints the
# cursor). Coordinates are physical screen pixels.
#
# Usage: powershell -File input.ps1 move 500 20, dblclick   (or @steps.txt, one step per line)

param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest)
$Steps = $Rest -join ' '
# `@file` reads the steps from a text file; results always go to C:\lintel\input.out too, because
# a task run in the interactive session has no console to read.
if ($Steps.StartsWith('@')) { $Steps = (Get-Content -Raw -Path $Steps.Substring(1)) -replace "`r?`n", ',' }
$ResultFile = 'C:\lintel\input.out'
Remove-Item -ErrorAction SilentlyContinue $ResultFile
# The window to drive is the shell harness unless C:\lintel\window-title.txt names another (the
# chrome example's window is "Lintel chrome").
$WindowTitle = 'Lintel Windows shell harness'
if (Test-Path 'C:\lintel\window-title.txt') { $WindowTitle = (Get-Content -Path 'C:\lintel\window-title.txt' -TotalCount 1).Trim() }
function Say([string]$text) { $text; Add-Content -Path $ResultFile -Value $text }

Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Native {
	[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
	[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
	[DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
	[DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
	[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
	[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
	[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
	[DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls, string title);
	[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
	[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
	[DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
	[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
	[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
	[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wparam, string lparam, uint flags, uint timeout, out IntPtr result);
	[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action, uint param, IntPtr value, uint flags);
	[DllImport("user32.dll")] public static extern uint GetWindowLong(IntPtr hwnd, int index);
	[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
	[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
}
'@

[void][Native]::SetProcessDPIAware()
$LEFTDOWN = 0x2; $LEFTUP = 0x4
$keys = @{ LWIN = 0x5B; SHIFT = 0x10; CTRL = 0x11; ALT = 0x12; LEFT = 0x25; UP = 0x26; RIGHT = 0x27; DOWN = 0x28; TAB = 0x09; ESC = 0x1B; ENTER = 0x0D; SPACE = 0x20 }

# The VM's absolute pointer overrides SetCursorPos, so moves go in as absolute device input.
function MoveTo([int]$x, [int]$y) {
	$w = [Native]::GetSystemMetrics(0); $h = [Native]::GetSystemMetrics(1)
	[Native]::mouse_event(0x8001, [uint32]([math]::Round($x * 65535.0 / ($w - 1))), [uint32]([math]::Round($y * 65535.0 / ($h - 1))), 0, [UIntPtr]::Zero)
}

# Logical offsets from the harness window's top-left (from the right edge when DX is negative), so a
# step does not depend on where the system cascaded the window.
function WindowPoint([double]$dx, [double]$dy) {
	$hwnd = [Native]::FindWindow('Window Class', $WindowTitle); $r = New-Object Native+RECT
	[void][Native]::GetWindowRect($hwnd, [ref]$r)
	$scale = [Native]::GetDpiForWindow($hwnd) / 96.0
	$x = if ($dx -ge 0) { $r.Left + $dx * $scale } else { $r.Right + $dx * $scale }
	return @([int]$x, [int]($r.Top + $dy * $scale))
}

# Button events carry the current position too (absolute), so the VM's pointer stays in step.
function Button([uint32]$flag) {
	$p = New-Object Native+POINT; [void][Native]::GetCursorPos([ref]$p)
	$w = [Native]::GetSystemMetrics(0); $h = [Native]::GetSystemMetrics(1)
	[Native]::mouse_event(0x8001 -bor $flag, [uint32]([math]::Round($p.X * 65535.0 / ($w - 1))), [uint32]([math]::Round($p.Y * 65535.0 / ($h - 1))), 0, [UIntPtr]::Zero)
}

# A click first nudges the pointer by a pixel and back, because the VM's absolute pointer
# sometimes drops the first button event after a pause.
function Nudge() {
	$p = New-Object Native+POINT; [void][Native]::GetCursorPos([ref]$p)
	MoveTo ($p.X + 2) $p.Y; Start-Sleep -Milliseconds 60; MoveTo $p.X $p.Y; Start-Sleep -Milliseconds 120
}

function Press([byte]$vk, [bool]$down) {
	[Native]::keybd_event($vk, 0, $(if ($down) { 0 } else { 2 }), [UIntPtr]::Zero)
}

foreach ($step in ($Steps -split ',')) {
	$part = $step.Trim() -split '\s+'
	switch ($part[0]) {
		'move' { MoveTo ([int]$part[1]) ([int]$part[2]) }
		'click' { Nudge; Button $LEFTDOWN; Start-Sleep -Milliseconds 40; Button $LEFTUP }
		'dblclick' {
			Nudge; foreach ($n in 1..2) { Button $LEFTDOWN; Start-Sleep -Milliseconds 40; Button $LEFTUP; Start-Sleep -Milliseconds 80 }
		}
		'down' { Button $LEFTDOWN }
		'up' { Button $LEFTUP }
		'drag' {
			$x1 = [int]$part[1]; $y1 = [int]$part[2]; $x2 = [int]$part[3]; $y2 = [int]$part[4]
			MoveTo $x1 $y1; Start-Sleep -Milliseconds 60
			Button $LEFTDOWN; Start-Sleep -Milliseconds 60
			foreach ($i in 1..20) { MoveTo ([int]($x1 + ($x2 - $x1) * $i / 20)) ([int]($y1 + ($y2 - $y1) * $i / 20)); Start-Sleep -Milliseconds 25 }
			Start-Sleep -Milliseconds 400
			Button $LEFTUP
		}
		'at' {
			$p = New-Object Native+POINT; $p.X = [int]$part[1]; $p.Y = [int]$part[2]
			$h = [Native]::WindowFromPoint($p); $b = New-Object System.Text.StringBuilder 64
			[void][Native]::GetClassName($h, $b, 64); Say "at $($p.X) $($p.Y): $($b.ToString())"
		}
		'movewin' { $p = WindowPoint ([double]$part[1]) ([double]$part[2]); MoveTo $p[0] $p[1] }
		'wait' { Start-Sleep -Milliseconds ([int]$part[1]) }
		'key' { $vk = $keys[$part[1].ToUpper()]; if (-not $vk) { $vk = [byte][char]$part[1].ToUpper() }; Press $vk $true; Press $vk $false }
		'chord' {
			$mod = $keys[$part[1].ToUpper()]; $vk = $keys[$part[2].ToUpper()]; if (-not $vk) { $vk = [byte][char]$part[2].ToUpper() }
			Press $mod $true; Start-Sleep -Milliseconds 60; Press $vk $true; Press $vk $false; Start-Sleep -Milliseconds 60; Press $mod $false
		}
		'rect' {
			$hwnd = [Native]::FindWindow('Window Class', $WindowTitle); $r = New-Object Native+RECT
			[void][Native]::GetWindowRect($hwnd, [ref]$r)
			Say "rect $($r.Left) $($r.Top) $($r.Right) $($r.Bottom)"
		}
		'pos' { $p = New-Object Native+POINT; [void][Native]::GetCursorPos([ref]$p); Say "pos $($p.X) $($p.Y)" }
		'hit' {
			$hwnd = [Native]::FindWindow('Window Class', $WindowTitle); $r = New-Object Native+RECT
			[void][Native]::GetWindowRect($hwnd, [ref]$r)
			$dx = [int]$part[1]; $dy = [int]$part[2]
			$x = if ($dx -ge 0) { $r.Left + $dx } else { $r.Right + $dx + 1 }
			$y = if ($dy -ge 0) { $r.Top + $dy } else { $r.Bottom + $dy + 1 }
			$lparam = [IntPtr](($y -band 0xffff) * 65536 + ($x -band 0xffff))
			$code = [Native]::SendMessage($hwnd, 0x84, [IntPtr]::Zero, $lparam)
			Say "hit $dx $dy screen $x $y -> $code"
		}
		'style' {
			$hwnd = [Native]::FindWindow('Window Class', $WindowTitle)
			$style = [Native]::GetWindowLong($hwnd, -16)
			Say ('style 0x{0:x8}' -f $style)
		}
		'theme' {
			$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
			$value = if ($part[1] -eq 'dark') { 0 } else { 1 }
			Set-ItemProperty -Path $key -Name AppsUseLightTheme -Value $value
			Set-ItemProperty -Path $key -Name SystemUsesLightTheme -Value $value
			$out = [IntPtr]::Zero
			[void][Native]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 2000, [ref]$out)
			Say "theme $($part[1])"
		}
		'textscale' {
			$key = 'HKCU:\Software\Microsoft\Accessibility'
			if (-not (Test-Path $key)) { New-Item -Path $key -Force | Out-Null }
			Set-ItemProperty -Path $key -Name TextScaleFactor -Value ([int]$part[1]) -Type DWord
			$out = [IntPtr]::Zero
			[void][Native]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'TextScaleFactor', 2, 2000, [ref]$out)
			Say "textscale $($part[1])"
		}
		'accent' {
			$rgb = [Convert]::ToUInt32($part[1], 16)
			$abgr = 0xff000000 -bor (($rgb -band 0xff) -shl 16) -bor ($rgb -band 0xff00) -bor (($rgb -shr 16) -band 0xff)
			Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\DWM' -Name AccentColor -Value ([BitConverter]::ToInt32([BitConverter]::GetBytes([uint32]$abgr), 0)) -Type DWord
			$out = [IntPtr]::Zero
			[void][Native]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 2000, [ref]$out)
			Say "accent $($part[1])"
		}
		'motion' {
			$on = if ($part[1] -eq 'on') { 1 } else { 0 }
			[void][Native]::SystemParametersInfo(0x1043, 0, [IntPtr]$on, 3)
			Say "motion $($part[1])"
		}
		'focus' { [void][Native]::SetForegroundWindow([Native]::FindWindow('Window Class', $WindowTitle)) }
	}
}
