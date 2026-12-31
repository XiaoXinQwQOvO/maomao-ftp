@echo off
setlocal
chcp 65001 >nul
cd /d "%~dp0"
set "CACHE=E:\agent临时文件\ftp-server-desktop"
set "TEMP=%CACHE%\temp"
set "TMP=%TEMP%"
set "CARGO_HOME=%CACHE%\cargo"
set "CARGO_TARGET_DIR=%CD%\src-tauri\target"
set "npm_config_cache=%CACHE%\npm"
if not exist "%TEMP%" mkdir "%TEMP%"
call npm install --no-fund --no-audit
if errorlevel 1 exit /b 1
call npm run tauri -- build
if errorlevel 1 exit /b 1
if not exist "dist" mkdir "dist"
copy /y "%CARGO_TARGET_DIR%\release\猫猫ftp.exe" "dist\猫猫ftp.exe" >nul
if errorlevel 1 exit /b 1
copy /y "%CARGO_TARGET_DIR%\release\bundle\nsis\猫猫ftp_*-setup.exe" "dist\" >nul
if errorlevel 1 exit /b 1
dir /b "dist\猫猫ftp*.exe"
