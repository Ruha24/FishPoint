@echo off
cd /d "%~dp0"
python -m pip install -q pyinstaller certifi || exit /b 1
python -m PyInstaller --noconfirm --onefile --windowed --name FishPoint --icon "%~dp0web\icon.ico" --add-data "%~dp0web;web" --add-data "%~dp0config.json;." --exclude-module merge --exclude-module scraper --exclude-module farmtrof_parse --exclude-module farmtrof_capture --exclude-module cafe_collect --exclude-module publish --workpath build --specpath build --distpath dist desktop.pyw
