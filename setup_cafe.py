"""Однократная локальная настройка секретов репозитория FishPoint."""
import configparser
import subprocess

import publish

ACCOUNT = publish.ROOT / "data" / "farmtrof-account.ini"
REPO = "Ruha24/FishPoint"


def main():
    config = configparser.ConfigParser(interpolation=None)
    try:
        with ACCOUNT.open(encoding="utf-8-sig") as src:
            config.read_file(src)
        email = config["farmtrof"]["email"]
        password = config["farmtrof"]["password"]
    except (OSError, configparser.Error, KeyError, UnicodeError):
        raise SystemExit("Проверьте формат data/farmtrof-account.ini") from None
    if "@" not in email or not password or "\n" in email + password:
        raise SystemExit("Заполните email и password в data/farmtrof-account.ini")
    gh = publish.gh()
    env = publish.gh_env()
    for key, value in (("FARMTROF_PASSWORD", password), ("FARMTROF_EMAIL", email)):
        result = subprocess.run([gh, "secret", "set", key, "--repo", REPO],
                                input=value.encode("utf-8"), capture_output=True, env=env)
        if result.returncode:
            raise SystemExit(f"GitHub не принял {key}. Проверьте права на Actions Secrets.")
    print("Оба секрета сохранены в GitHub Actions для " + REPO)
    print("После успешного сбора очистите локальный пароль.")


if __name__ == "__main__":
    main()
