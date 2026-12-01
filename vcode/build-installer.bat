@echo off
setlocal
cd /d "%~dp0"

rem Make sure the Rust toolchain is reachable even in a fresh shell.
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

echo Building vcode (release)...
cargo build --release --bin vcode
if errorlevel 1 (
    echo.
    echo Build failed. Make sure the Rust GNU toolchain and MinGW are installed.
    pause
    exit /b 1
)

echo.
echo Building the installer (embeds vcode.exe)...
cargo build --release --features setup --bin vcode-setup
if errorlevel 1 (
    echo.
    echo Installer build failed.
    pause
    exit /b 1
)

echo.
echo Done:
echo   %CD%\target\release\vcode.exe
echo   %CD%\target\release\vcode-setup.exe
echo.
echo Run vcode-setup.exe to install vcode for the current user.
pause
