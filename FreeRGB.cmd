@echo off
cd /d "%~dp0"
if exist "target\release\FreeRGB.exe" (
 start "" "target\release\FreeRGB.exe"
 exit /b
)
if not exist "target\debug\FreeRGB.exe" call build.cmd
if not exist "target\debug\FreeRGB.exe" (
 pause
 exit /b 1
)
start "" "target\debug\FreeRGB.exe"
