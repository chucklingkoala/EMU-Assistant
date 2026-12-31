@echo off
setlocal
set "ANDROID_HOME=%~dp0.gradle\sdk"
set "ANDROID_USER_HOME=%~dp0.gradle\user"
set "GRADLE_USER_HOME=%~dp0.gradle\user-home"
if not exist "%ANDROID_HOME%\platforms\android-35\android.jar" goto missing
if not exist "%GRADLE_USER_HOME%\wrapper\dists\gradle-8.9-bin" goto missing
call "%~dp0gradlew.bat" -p "%~dp0." --offline --max-workers=3 testDebugUnitTest :app:assembleDebug
exit /b %errorlevel%

:missing
echo Local SDK or Gradle cache missing. See android/README.md for initial setup.
exit /b 1
