@echo off
setlocal
cd /d "%~dp0..\.." || exit /b 1
if not exist dist mkdir dist
if /i "%~1"=="test" goto tests
"%SystemRoot%\Microsoft.NET\Framework\v4.0.30319\csc.exe" /nologo /target:winexe /platform:anycpu /optimize+ /codepage:65001 /win32icon:web\icon.ico /win32manifest:tools\FishPointCheck\app.manifest /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:System.Web.Extensions.dll /out:dist\FishPoint-Check.exe tools\FishPointCheck\*.cs
exit /b %errorlevel%
:tests
if not exist build mkdir build
"%SystemRoot%\Microsoft.NET\Framework\v4.0.30319\csc.exe" /nologo /codepage:65001 /reference:System.Web.Extensions.dll /out:build\FishPointCheckTests.exe tests\FishPointCheckTests.cs tools\FishPointCheck\Events.cs tools\FishPointCheck\DataFields.cs tools\FishPointCheck\Monitor.cs tools\FishPointCheck\NetTrace.cs || exit /b 1
build\FishPointCheckTests.exe
exit /b %errorlevel%
