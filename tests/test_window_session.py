import threading
import time
import unittest
from http.client import HTTPConnection
from http.server import ThreadingHTTPServer

from server import Handler, WindowSession


class WindowSessionTest(unittest.TestCase):
    def setUp(self):
        self.srv = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.addCleanup(self.srv.server_close)
        threading.Thread(target=self.srv.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(self.srv.shutdown)

    def connect(self):
        conn = HTTPConnection(*self.srv.server_address, timeout=2)
        self.addCleanup(conn.close)
        conn.request("GET", "/api/window")
        response = conn.getresponse()
        self.addCleanup(response.close)
        return response

    def wait_pages(self, count):
        deadline = time.monotonic() + 2
        while self.srv.window.pages != count and time.monotonic() < deadline:
            time.sleep(0.01)
        self.assertEqual(self.srv.window.pages, count)

    def test_browser_handoff_reload_and_close(self):
        session = self.srv.window = WindowSession()
        long_ago = time.monotonic() - 60
        self.assertTrue(session.keep_alive(time.monotonic()))
        self.assertFalse(session.keep_alive(long_ago))
        page = self.connect()
        self.assertEqual(page.getheader("Content-Type"), "text/event-stream")
        self.assertEqual(page.readline(), b"retry: 1000\n")
        self.assertTrue(session.keep_alive(long_ago))

        page.close()
        self.wait_pages(0)
        self.assertTrue(session.keep_alive(long_ago))
        reloaded = self.connect()
        second = self.connect()
        self.wait_pages(2)
        reloaded.close()
        self.wait_pages(1)
        self.assertTrue(session.keep_alive(long_ago))
        second.close()
        self.wait_pages(0)
        session.disconnected = long_ago
        self.assertFalse(session.keep_alive(long_ago))

    def test_standalone_server_stops_reconnects(self):
        self.assertEqual(self.connect().status, 204)
