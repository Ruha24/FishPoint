@echo off
setlocal
cd /d "%~dp0"
if exist data\collector (
  set "PYTHONIOENCODING=utf-8"
  python server.py
  exit /b
)
if not exist "dist\FishPoint.exe" call build.bat
if errorlevel 1 exit /b 1
start "" "dist\FishPoint.exe"
