# Invokes a named button of the harness window through UI Automation, as a screen reader would.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: powershell -File uia-invoke.ps1 [-Name Press_me] (the VM runner splits arguments on spaces, so a name with spaces is written with underscores)

param(
	[string]$Name = 'Press me',
	[string]$ProcessName = 'lintel-windows-harness'
)

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$Name = $Name -replace "_", " "
$process = Get-Process -Name $ProcessName -ErrorAction Stop | Select-Object -First 1
$root = [System.Windows.Automation.AutomationElement]::RootElement
$window = $root.FindFirst([System.Windows.Automation.TreeScope]::Children,
	(New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty, $process.Id)))
$button = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
	(New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $Name)))
if (-not $button) { Write-Error "no element named $Name"; exit 2 }
$button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
"invoked $Name"
