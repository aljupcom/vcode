@echo off
setlocal
cd /d "%~dp0"

rem Make sure the Rust toolchain is reachable even in a fresh shell.
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

echo [1/2] Building vcode (release)...
cargo build --release --bin vcode
if errorlevel 1 (
    echo.
    echo Build failed. Make sure the Rust GNU toolchain and MinGW are installed.
    pause
    exit /b 1
)

echo [2/2] Building self-contained interactive installer (vcode-setup.exe)...
cargo build --release --bin vcode-setup --features bundle-installer
if errorlevel 1 (
    echo.
    echo Installer build failed.
    pause
    exit /b 1
)

echo.
echo Build complete:
echo   Editor:    %CD%\target\release\vcode.exe
echo   Installer: %CD%\target\release\vcode-setup.exe
pause
