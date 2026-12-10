@echo off
rem Jarvis quick update: copies the new executables and command packs over an installed Jarvis.
setlocal
set "SRC=%~dp0files"
set "DST="
rem Jarvis passes its own folder when it updates itself
if not "%~1"=="" if exist "%~1\jarvis-gui.exe" set "DST=%~1"
if "%DST%"=="" if exist "%LOCALAPPDATA%\Jarvis\jarvis-gui.exe" set "DST=%LOCALAPPDATA%\Jarvis"
if "%DST%"=="" if exist "%ProgramFiles%\Jarvis\jarvis-gui.exe" set "DST=%ProgramFiles%\Jarvis"
if "%DST%"=="" (
    echo Jarvis install folder was not found. Install Jarvis with the full installer first.
    pause
    exit /b 1
)

rem a folder like Program Files needs administrator rights
copy /y nul "%DST%\.jarvis-write-test" >nul 2>&1
if errorlevel 1 (
    powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -ArgumentList '\"%DST%\"' -Verb RunAs"
    exit /b
)
del "%DST%\.jarvis-write-test" >nul 2>&1

echo Updating Jarvis in "%DST%" ...
taskkill /IM jarvis-app.exe /F >nul 2>&1
taskkill /IM jarvis-gui.exe /F >nul 2>&1
timeout /t 2 /nobreak >nul

robocopy "%SRC%" "%DST%" /E /NFL /NDL /NJH /NJS /NP
if errorlevel 8 (
    echo Copy failed.
    pause
    exit /b 1
)

echo Done. Starting Jarvis...
start "" "%DST%\jarvis-gui.exe"
timeout /t 3 /nobreak >nul
