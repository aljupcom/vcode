@echo off
setlocal
cd /d "%~dp0"

if not exist "target\release\vcode.exe" (
    echo vcode.exe was not found. Run build.bat first.
    pause
    exit /b 1
)

start "" "target\release\vcode.exe" %*
