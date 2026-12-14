@echo off
setlocal
cd /d "%~dp0"
python -m pip install -q pyinstaller certifi || exit /b 1
rem Some Python distributions require a separate CA rejection list next to ssl.py.
set "SSL_DATA="
for /f "delims=" %%F in ('python -c "import ssl, pathlib; print(pathlib.Path(ssl.__file__).with_name('codex-rejected-cas.pem'))"') do if exist "%%F" set SSL_DATA=--add-data "%%F;."
python -m PyInstaller --noconfirm --onefile --windowed --name FishPoint --icon "%~dp0web\icon.ico" --add-data "%~dp0web;web" --add-data "%~dp0config.json;." %SSL_DATA% --exclude-module merge --exclude-module scraper --exclude-module farmtrof_parse --exclude-module farmtrof_capture --exclude-module cafe_collect --exclude-module publish --workpath build --specpath build --distpath dist desktop.pyw
