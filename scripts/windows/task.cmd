@echo off
rem Runs the input steps in the interactive desktop session as a one-shot scheduled task, because
rem processes started by guestcontrol cannot send input to the visible desktop.
rem
rem (c) Copyright 2026 Liminal HQ, Scott Morris
rem SPDX-License-Identifier: Apache-2.0 OR MIT
schtasks /create /f /tn lintelinput /sc once /st 23:59 /it /ru User /tr "powershell -NoProfile -ExecutionPolicy Bypass -File C:\lintel\input.ps1 @C:\lintel\lintel-steps.txt" >nul
schtasks /run /tn lintelinput >nul
