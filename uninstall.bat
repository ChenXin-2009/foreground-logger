@echo off
setlocal enabledelayedexpansion

set "INSTALL_DIR=%LOCALAPPDATA%\foreground-logger"
echo === Foreground Logger Uninstaller ===
echo.

echo [1/3] Stopping running process...
taskkill /f /im "foreground-logger.exe" >nul 2>&1
echo Done.

echo [2/3] Removing auto-start registry key...
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v "ForegroundLogger" /f >nul 2>&1
echo Done.

echo [3/3] Removing files...
set /p DELETE_DATA="Delete data directory (including activity.db)? (y/N): "
if /i "!DELETE_DATA!"=="y" (
    if exist "%INSTALL_DIR%" (
        rmdir /s /q "%INSTALL_DIR%"
        echo All files removed.
    )
) else (
    if exist "%INSTALL_DIR%\foreground-logger.exe" del /q "%INSTALL_DIR%\foreground-logger.exe"
    echo Binary removed. Data kept at: %INSTALL_DIR%
)
echo.
echo === Uninstall Complete ===
pause
