@echo off
cd /d "%~dp0"
python -m pip install -q pyinstaller
python -m PyInstaller --noconfirm --onefile --windowed --name FishPoint --icon "%~dp0web\icon.ico" --add-data "%~dp0web;web" --add-data "%~dp0config.json;." --hidden-import merge --hidden-import gametime --hidden-import scraper --hidden-import farmtrof_parse --workpath build --specpath build --distpath dist desktop.pyw
