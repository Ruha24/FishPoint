import os
import unittest
from unittest.mock import Mock, call, patch

import cloud_login as auth


ACCOUNTS = [("основной", "one@example.org", "first"),
            ("резервный", "two@example.org", "second")]


def failed_page(panel, text="", password_step=False):
    page = Mock()

    def locator(selector):
        node = Mock()
        node.is_visible.return_value = selector == panel or (password_step and selector == "#login-pass")
        node.inner_text.return_value = text + " private@example.org"
        return node

    page.locator.side_effect = locator
    return page


class FarmTrofLoginTests(unittest.TestCase):
    @patch.dict(os.environ, {}, clear=True)
    def test_account_order_and_cleanup(self):
        for prefix, (_, email, password) in zip(("FARMTROF_", "FARMTROF_BACKUP_"), ACCOUNTS):
            os.environ[prefix + "EMAIL"] = email
            os.environ[prefix + "PASSWORD"] = password
        self.assertEqual(auth.read_accounts(), ACCOUNTS)
        self.assertFalse(any(key.startswith("FARMTROF_") for key in os.environ))
        with self.assertRaises(SystemExit):
            auth.read_accounts()

    @patch.dict(os.environ, {}, clear=True)
    def test_no_mixing_or_duplicate_accounts(self):
        os.environ.update(FARMTROF_EMAIL="one@example.org", FARMTROF_BACKUP_PASSWORD="second")
        with self.assertRaises(SystemExit):
            auth.read_accounts()
        os.environ.update(FARMTROF_EMAIL="one@example.org", FARMTROF_PASSWORD="first",
                          FARMTROF_BACKUP_EMAIL="ONE@example.org", FARMTROF_BACKUP_PASSWORD="second")
        self.assertEqual(auth.read_accounts(), ACCOUNTS[:1])

    @patch.object(auth, "login")
    def test_primary_success(self, login):
        browser = Mock()
        page = auth.signed_in_page(browser, ACCOUNTS)
        login.assert_called_once_with(page, *ACCOUNTS[0][1:])
        browser.new_page.assert_called_once_with(locale="ru-RU")

    def test_backup_has_its_own_page(self):
        for panel, text in (("#mail-panel", ""), ("#missing-panel", ""),
                            ("#review-panel", ""), ("#login-msg", "Пароль не подошёл")):
            with self.subTest(panel=panel, text=text):
                browser = Mock()
                first, second = failed_page(panel, text), Mock()
                browser.new_page.side_effect = [first, second]
                with patch.object(auth, "login", side_effect=[TimeoutError(), None]) as login:
                    self.assertIs(auth.signed_in_page(browser, ACCOUNTS), second)
                first.close.assert_called_once()
                self.assertEqual(login.call_args_list, [call(first, *ACCOUNTS[0][1:]),
                                                        call(second, *ACCOUNTS[1][1:])])

    def test_password_form_rejects_primary(self):
        first = failed_page("#login-msg", "Не удалось войти.", password_step=True)
        browser = Mock()
        second = Mock()
        browser.new_page.side_effect = [first, second]
        with patch.object(auth, "login", side_effect=[TimeoutError(), None]):
            self.assertIs(auth.signed_in_page(browser, ACCOUNTS), second)

    def test_site_errors_stop_without_retry_or_sensitive_output(self):
        for text in ("Слишком много попыток", "Ошибка сервера", "Пройдите проверку",
                     "Подтвердите, что вы не робот", "Доступ ограничен", "Попробуйте позже"):
            browser = Mock()
            browser.new_page.return_value = failed_page("#login-msg", text, password_step=True)
            with patch.object(auth, "login", side_effect=TimeoutError("secret")), \
                 self.assertRaises(auth.CollectionError) as caught:
                auth.signed_in_page(browser, ACCOUNTS)
            self.assertNotIn("private", str(caught.exception))
            self.assertNotIn("secret", str(caught.exception))
            self.assertEqual(browser.new_page.call_count, 1)

    def test_http_failure_stops_before_form(self):
        browser = Mock()
        page = browser.new_page.return_value
        page.goto.return_value = Mock(ok=False, status=503)
        with self.assertRaisesRegex(auth.CollectionError, "HTTP 503"):
            auth.signed_in_page(browser, ACCOUNTS)
        page.locator.assert_not_called()
        self.assertEqual(browser.new_page.call_count, 1)
