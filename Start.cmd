@echo off
setlocal
cd /d "%~dp0"
if exist "%~dp0bin\ffmpeg.exe" set "PATH=%~dp0bin;%PATH%"
where py >nul 2>&1
if not errorlevel 1 (
    py -3 pocketshift.py
) else (
    python pocketshift.py
)
if errorlevel 1 (
    echo.
    echo If the converter did not start, check the setup steps in README.md.
    pause
)
endlocal
