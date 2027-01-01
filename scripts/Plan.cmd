@echo off
setlocal
cd /d "%~dp0.." || exit /b 1
rem The portable build environment is optional. Installed tools work as usual.
if exist ".local\rust\bin\cargo.exe" (
    set "PATH=%CD%\.local\rust\bin;%CD%\.local\msvc\bin\Hostx64\x64;%PATH%"
    if exist ".local\cargo\registry" set "CARGO_HOME=%CD%\.local\cargo"
    if exist ".local\msvc\lib\x64" (
        set "LIB=%CD%\.local\msvc\lib\x64;%CD%\.local\sdk\um\x64;%CD%\.local\sdk\ucrt\x64;%LIB%"
        set "INCLUDE=%CD%\.local\msvc\include;%CD%\.local\sdk\ucrt;%CD%\.local\sdk\shared;%CD%\.local\sdk\um;%CD%\.local\sdk\winrt;%INCLUDE%"
    )
)
if exist ".local\python\python.exe" set "PATH=%CD%\.local\python;%PATH%"
cargo plan
if errorlevel 1 (
    echo Use Rust and Python with NumPy and Pillow. See README.md.
    if /i not "%~1"=="--no-open" pause
    exit /b 1
)
if not exist "target\preview\world-plan.html" exit /b 1
if /i not "%~1"=="--no-open" start "" "target\preview\world-plan.html"
