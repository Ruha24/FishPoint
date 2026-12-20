"""Вход для кафе. Данные аккаунтов не попадают в журнал."""
import os
from urllib.parse import urlsplit

SITE = "https://rr4farmtrof.com"


class CollectionError(Exception):
    """В журнал попадают только заранее заданные сообщения без данных аккаунта."""


class AccountUnavailable(CollectionError):
    """Только ошибка конкретного аккаунта допускает резервный вход."""


def login_problem(page):
    message = page.locator("#login-msg")
    text = message.inner_text(timeout=1000).casefold() if message.is_visible() else ""
    if any(w in text for w in ("слишком", "много попыт", "позже", "лимит", "часто", "подожд",
                               "огранич", "too many", "limit", "later", "wait")):
        return CollectionError("Сайт просит отложить вход.")
    if any(w in text for w in ("капч", "робот", "captcha", "блокир", "забан", "запрещ",
                               "подозр", "безопасн", "защит", "проверку", "доступ",
                               "blocked", "denied", "banned", "security", "verify")):
        return CollectionError("Сайт ограничил вход или требует проверку.")
    if any(w in text for w in ("связаться с сайтом", "сервер", "техническ", "network", "server")):
        return CollectionError("Ошибка связи с сайтом.")
    for selector, reason in (
        ("#mail-panel", "Сайт просит подтвердить почту."),
        ("#review-panel", "Для проверки аккаунта сайт просит обратиться в поддержку."),
        ("#missing-panel", "Сайт не нашёл аккаунт."),
    ):
        if page.locator(selector).is_visible():
            return AccountUnavailable(reason)
    if text:
        if any(w in text for w in ("пароль не подош", "неверный пароль", "wrong password")):
            return AccountUnavailable("Сайт отклонил пароль.")
        if page.locator("#login-pass").is_visible():
            return AccountUnavailable("Форма вернула ошибку после ввода пароля.")
        return CollectionError("Форма входа вернула ошибку.")
    return CollectionError("Переход после входа не завершён.")


def login(page, email, password):
    page.set_default_timeout(25000)
    response = page.goto(SITE + "/pages/login.php", wait_until="domcontentloaded")
    if response and not response.ok:
        raise CollectionError(f"Страница входа вернула HTTP {response.status}.")
    for selector, value, button in (("#login-email", email, "#email-next"),
                                    ("#login-pass", password, "#login-btn")):
        print("Ожидаю форму почты" if selector == "#login-email" else "Ожидаю форму пароля")
        page.locator(selector).wait_for(state="visible")
        url = urlsplit(page.url)
        if (url.scheme, url.netloc, url.path) != ("https", "rr4farmtrof.com", "/pages/login.php"):
            raise CollectionError("Неожиданный адрес страницы входа.")
        page.locator(selector).fill(value)
        page.locator(button).click()
    print("Ожидаю завершения входа")
    page.wait_for_function("location.pathname !== '/pages/login.php'")
    url = urlsplit(page.url)
    if (url.scheme, url.netloc) != ("https", "rr4farmtrof.com"):
        raise CollectionError("Неожиданный адрес после входа.")


def open_section(page, path):
    response = page.goto(SITE + path, wait_until="domcontentloaded")
    url = urlsplit(page.url)
    if (url.scheme, url.netloc, url.path) != ("https", "rr4farmtrof.com", path):
        raise CollectionError("Сайт перенаправил на другую страницу. Повторного входа не будет.")
    if response and response.status in (401, 403, 429):
        raise CollectionError(f"ФармТроф ограничил доступ (HTTP {response.status}).")
    if not response or not response.ok:
        raise RuntimeError("Раздел временно недоступен.")


def read_accounts():
    accounts = []
    for prefix, label in (("FARMTROF_", "основной"), ("FARMTROF_BACKUP_", "резервный")):
        email = os.environ.pop(prefix + "EMAIL", "").strip()
        password = os.environ.pop(prefix + "PASSWORD", "")
        if email and password and not any(email.casefold() == a[1].casefold() for a in accounts):
            accounts.append((label, email, password))
    if not accounts:
        raise SystemExit("Не настроен вход на ФармТроф.")
    return accounts


def signed_in_page(browser, accounts, **options):
    for index, (label, email, password) in enumerate(accounts):
        page = browser.new_page(locale="ru-RU", **options)
        # Даже если после входа сайт сам откроет ленту, не загружаем её под аккаунтом.
        page.context.route("**/assets/data/points-page-v1.json*", lambda route: route.abort())
        print(f"Вход на ФармТроф ({label} аккаунт)")
        try:
            login(page, email, password)
        except CollectionError:
            raise
        except Exception:
            try:
                error = login_problem(page)
            except Exception:
                error = CollectionError("Не удалось загрузить форму входа.")
            if not isinstance(error, AccountUnavailable) or index + 1 == len(accounts):
                raise error from None
            print(f"{error} Пробую резервный аккаунт.")
            page.close()
        else:
            print(f"Вход выполнен ({label} аккаунт)")
            return page
