# Dumps the UI Automation tree of the harness window as indented text: control type, name,
# class name and the values the toggle and value patterns report. Used as the W4 golden.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: powershell -File uia-dump.ps1 -ProcessName lintel-windows-harness [-Out C:\path\uia.txt]

param(
	[string]$ProcessName = 'lintel-windows-harness',
	[string]$Out = ''
)

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$lines = New-Object System.Collections.Generic.List[string]
$process = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $process) {
	Write-Error "no process named $ProcessName"
	exit 2
}

$root = [System.Windows.Automation.AutomationElement]::RootElement
$condition = New-Object System.Windows.Automation.PropertyCondition(
	[System.Windows.Automation.AutomationElement]::ProcessIdProperty, $process.Id)
$windows = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $condition)
$walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker

function Describe($element) {
	$info = $element.Current
	$text = '{0} name="{1}"' -f $info.ControlType.ProgrammaticName, $info.Name
	if ($info.ClassName) { $text += ' class="' + $info.ClassName + '"' }
	if ($info.AutomationId) { $text += ' id="' + $info.AutomationId + '"' }
	if (-not $info.IsEnabled) { $text += ' disabled' }
	if ($info.IsKeyboardFocusable) { $text += ' focusable' }
	$patterns = @()
	foreach ($pattern in $element.GetSupportedPatterns()) { $patterns += ($pattern.ProgrammaticName -replace 'Identifiers\.Pattern$', '') }
	if ($patterns.Count -gt 0) { $text += ' patterns=[' + ($patterns -join ',') + ']' }
	$toggle = $null
	if ($element.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$toggle)) {
		$text += ' toggle=' + $toggle.Current.ToggleState
	}
	$value = $null
	if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$value)) {
		$text += ' value="' + $value.Current.Value + '"'
	}
	return $text
}

function Walk($element, [int]$depth) {
	$lines.Add((('  ' * $depth) + (Describe $element)))
	$child = $walker.GetFirstChild($element)
	while ($child -ne $null) {
		Walk $child ($depth + 1)
		$child = $walker.GetNextSibling($child)
	}
}

foreach ($window in $windows) { Walk $window 0 }
if ($Out) { $lines | Set-Content -Encoding UTF8 -Path $Out } else { $lines }
