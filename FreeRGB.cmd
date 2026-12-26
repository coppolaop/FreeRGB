@echo off
setlocal
cd /d "%~dp0"
set "FREERGB_EXEC=%~dp0target\release\FreeRGB.exe"
if exist "%FREERGB_EXEC%" goto launch
set "FREERGB_EXEC=%~dp0target\debug\FreeRGB.exe"
if not exist "%FREERGB_EXEC%" call build.cmd
if not exist "%FREERGB_EXEC%" (
 pause
 exit /b 1
)
:launch
powershell.exe -NoProfile -Command "Start-Process -FilePath $env:FREERGB_EXEC -WorkingDirectory (Split-Path $env:FREERGB_EXEC) -Verb RunAs"
