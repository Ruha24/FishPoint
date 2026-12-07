import os
import sys
from pathlib import Path

FROZEN = getattr(sys, "frozen", False)
APP = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent))
if FROZEN:
    DATA = Path(os.environ.get("LOCALAPPDATA") or Path.home()) / "FishPoint"
else:
    DATA = APP / "data"
