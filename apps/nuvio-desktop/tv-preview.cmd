@echo off
rem Nuvio TV preview til Windows med eksempeldata (ingen login eller server).
rem Bruger den byggede exe hvis den findes; ellers bygger den med cargo.
setlocal
cd /d "%~dp0..\.."
if exist "target\release\nuvio-tv.exe" (
    start "" "target\release\nuvio-tv.exe" --demo
    exit /b 0
)
where cargo >nul 2>nul
if errorlevel 1 set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cargo run --release -p nuvio-desktop --bin nuvio-tv -- --demo
