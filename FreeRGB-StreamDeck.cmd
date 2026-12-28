@echo off
powershell.exe -NoProfile -File "%~dp0tools\icue-bridge\start.ps1"
if errorlevel 1 pause
