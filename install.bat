@echo off
setlocal enabledelayedexpansion

cd /d "%~dp0"

set "INSTALL_DIR=%LOCALAPPDATA%\foreground-logger"
set "EXE_PATH=%INSTALL_DIR%\foreground-logger.exe"
set "TASK_NAME=ForegroundLogger"

echo === Foreground Logger Installer ===
echo.

where rustc >nul 2>&1
if %ERRORLEVEL% NEQ 0 (
    echo [1/4] Rust not found. Downloading rustup-init.exe...
    powershell -Command "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -Uri 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile '%TEMP%\rustup-init.exe' -UseBasicParsing"
    echo Running rustup-init.exe...
    start /wait "" "%TEMP%\rustup-init.exe" -y --default-toolchain stable --profile minimal
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    echo.
) else (
    for /f "tokens=*" %%a in ('rustc --version') do echo [1/4] Rust found: %%a
)

echo [2/4] Building project (release mode)...
cargo build --release
if %ERRORLEVEL% NEQ 0 (
    echo [ERROR] Build failed!
    pause
    exit /b 1
)
echo.

echo [3/4] Installing to %INSTALL_DIR%...
if not exist "%INSTALL_DIR%" mkdir "%INSTALL_DIR%"
copy /y "target\release\foreground-logger.exe" "%EXE_PATH%" >nul
echo Binary copied.
echo.

echo [4/4] Setting auto-start (registry Run key)...
reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v "ForegroundLogger" /t REG_SZ /d "%EXE_PATH%" /f >nul 2>&1
echo Auto-start registered.
echo.

echo Starting Foreground Logger...
start "" "%EXE_PATH%"
echo.
echo === Installation Complete ===
echo Binary: %EXE_PATH%
echo Data:   %INSTALL_DIR%\activity.db
echo.
pause
