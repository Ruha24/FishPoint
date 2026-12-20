"""Единая версия клиента и утилит публикации."""
import tomllib
from pathlib import Path

VERSION = tomllib.loads(Path(__file__).with_name("Cargo.toml").read_text("utf-8"))["package"]["version"]
