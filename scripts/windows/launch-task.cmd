@echo off
rem Starts the harness detached in the interactive desktop session as a one-shot scheduled task.
rem
rem (c) Copyright 2026 Liminal HQ, Scott Morris
rem SPDX-License-Identifier: Apache-2.0 OR MIT
schtasks /create /f /tn lintellaunch /sc once /st 23:59 /it /ru User /tr "powershell -NoProfile -ExecutionPolicy Bypass -File C:\lintel\launch.ps1" >nul
schtasks /run /tn lintellaunch >nul
