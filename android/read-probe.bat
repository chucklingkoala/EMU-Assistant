@echo off
setlocal
set "ADB=%~dp0.gradle\sdk\platform-tools\adb.exe"
if not exist "%ADB%" set "ADB=adb"
set "LOG=usb-probe.log"
if /i "%~1"=="previous" set "LOG=usb-probe.previous.log"
"%ADB%" -d shell run-as com.chucklingkoala.emuassistant tail -n 100 no_backup/%LOG%
exit /b %errorlevel%
