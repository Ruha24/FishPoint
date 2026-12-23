@echo off
setlocal
cd /d "%~dp0..\.." || exit /b 1
if not exist dist mkdir dist
if not exist build mkdir build
set "METADATA="
for /d %%V in ("%ProgramFiles(x86)%\Windows Kits\10\UnionMetadata\10.*") do if exist "%%V\Windows.winmd" set "METADATA=%%V\Windows.winmd"
if not defined METADATA exit /b 1
set "TARGET=/target:winexe /out:dist\FishPoint-Catch.exe /win32icon:web\icon.ico /win32manifest:tools\FishPointCatch\app.manifest"
if /i "%~1"=="test" set "TARGET=/target:exe /main:CatchTests /out:build\FishPointCatchTests.exe tests\FishPointCatchTests.cs"
"%SystemRoot%\Microsoft.NET\Framework\v4.0.30319\csc.exe" /nologo /codepage:65001 /optimize+ /platform:anycpu %TARGET% /r:"%METADATA%" /r:System.Runtime.dll /r:System.Runtime.InteropServices.WindowsRuntime.dll /r:System.Runtime.WindowsRuntime.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll /resource:web\cafe-fish.json,fish.json /resource:tools\FishPointCatch\equipment.tsv,equipment.tsv tools\FishPointCheck\NetTrace.cs tools\FishPointCatch\*.cs || exit /b 1
if /i "%~1"=="test" build\FishPointCatchTests.exe "%~2" "%~3"
exit /b %errorlevel%
