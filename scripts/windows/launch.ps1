# Starts the harness detached in the interactive session, with stderr in a log, and prints its PID.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: powershell -File launch.ps1 -Dir C:\lintel -Log run.log [-Arguments "--renderer cpu"]

param(
	[string]$Dir = 'C:\lintel',
	[string]$Log = 'run.log',
	[string]$Arguments = ''
)

# Under a scheduled task the log name and arguments come from launch.txt (line 1 and 2).
$file = Join-Path $Dir 'lintel-launch.txt'
if (Test-Path $file) {
	$lines = @(Get-Content -Path $file)
	if ($lines.Count -ge 1 -and $lines[0]) { $Log = $lines[0] }
	if ($lines.Count -ge 2) { $Arguments = $lines[1] }
}
$exe = Join-Path $Dir 'lintel-windows-harness.exe'
$err = Join-Path $Dir $Log
$out = Join-Path $Dir ($Log + '.out')
$env:LINTEL_LOG_STATE = '1'
$splat = @{ FilePath = $exe; WorkingDirectory = $Dir; RedirectStandardError = $err; RedirectStandardOutput = $out; PassThru = $true; WindowStyle = 'Hidden' }
if ($Arguments) { $splat.ArgumentList = $Arguments }
$process = Start-Process @splat
$process.Id
