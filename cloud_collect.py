"""Вход только для кафе. Точки читаем отдельно из публичной ленты."""
import os
import time

import cloud_cafe
import cloud_points
from cloud_login import CollectionError, read_accounts, signed_in_page


def collect(browser, accounts, points_ready):
    started = int(time.time() * 1000)
    page = signed_in_page(browser, accounts[:1], viewport={"width": 1440, "height": 960},
                          service_workers="block")
    try:
        cloud_cafe.export(cloud_cafe.collect(page), started)
        cafe_ok = True
    except CollectionError:
        raise
    except Exception:
        print("::warning::Заказы кафе не собраны. Оставляем прошлые заказы.")
        cafe_ok = False
    finally:
        page.close()

    if not points_ready:
        print("::warning::Нет проверенной базы для сравнения. Пропускаем точки.")
        return False
    try:
        cloud_points.save(cloud_points.collect())
    except Exception:
        print("::warning::Точки ФармТрофа не собраны. Сохраняем предыдущие посты.")
        return False
    return cafe_ok


def main():
    from playwright.sync_api import sync_playwright
    accounts = read_accounts()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chrome")
        try:
            complete = collect(browser, accounts, os.environ.get("POINTS_READY") == "success")
        except CollectionError as exc:
            raise SystemExit(str(exc)) from None
        except Exception:
            raise SystemExit("Не удалось начать сбор ФармТрофа.") from None
        finally:
            browser.close()
    if not complete:
        raise SystemExit("Часть данных ФармТрофа не обновлена.")


if __name__ == "__main__":
    main()
