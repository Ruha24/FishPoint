@echo off
setlocal
cd /d "%~dp0"
if exist "build\cargo\bin\cargo.exe" (
  set "CARGO_HOME=%CD%\build\cargo"
  set "RUSTUP_HOME=%CD%\build\rustup"
  set "PATH=%CD%\build\cargo\bin;%CD%\build\mingw64\bin;%PATH%"
)
cargo build --locked --release || exit /b 1
if not exist dist mkdir dist
copy /y "target\release\FishPoint.exe" "dist\FishPoint.exe" >nul || exit /b 1
powershell.exe -NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; $f=Get-Item -LiteralPath 'dist\FishPoint.exe'; $v=$f.VersionInfo.ProductVersion; if (!$v) {exit 1}; $j=[ordered]@{version=$v;file=$f.Name;sha256=[BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($f.FullName))).Replace('-','').ToLowerInvariant();size=$f.Length}; [IO.File]::WriteAllText((Join-Path $f.DirectoryName 'version.json'),(ConvertTo-Json $j))" || exit /b 1
echo dist\FishPoint.exe
