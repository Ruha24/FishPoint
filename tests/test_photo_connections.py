"""Настоящий парсер HTTP/1.1, ответы из памяти, никаких подключений к сети."""

import http.client
import io
import ssl
import tempfile
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

import photo_reader

FARM = "rr4farmtrof.com"
RF = "rf4-map.ru"
JPEG = b"\xff\xd8\xfftest\xff\xd9"
OK = (b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\n"
      b"Content-Length: 9\r\nSet-Cookie: ignored=1\r\n\r\n" + JPEG)


class Socket:
    def __init__(self, server, host):
        self.server = server
        self.host = host
        self.closed = self.ended = False

    def sendall(self, data):
        assert not self.closed
        path = data.split()[1].decode()
        self.server.requests.append((self.host, path, data))
        self.response = self.server.reply(self.host, path)

    def makefile(self, mode):
        return io.BytesIO(self.response)

    def pending(self):
        return 0

    def close(self):
        self.closed = True


class ConnectionTests(unittest.TestCase):
    def setUp(self):
        self.requests = []
        self.sockets = []
        self.pool = photo_reader.PhotoConnections(ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT))
        self.addCleanup(self.pool.close)

        def connect(client):
            client.sock = Socket(self, client.host)
            self.sockets.append(client.sock)

        self.enterContext(patch.object(http.client.HTTPSConnection, "connect", connect))
        self.enterContext(patch("photo_reader.select.select",
                                lambda r, w, x, t: (r if r[0].ended else [], [], [])))

    @staticmethod
    def reply(host, path):
        if host == FARM:
            location = "https://" + photo_reader.FARM_STORAGE + photo_reader.FARM_BUCKET + path
            return (f"HTTP/1.1 302 Found\r\nLocation: {location}\r\n"
                    "Content-Length: 4\r\n\r\nnext").encode()
        return OK

    def test_same_requests_keep_connections_separate_by_host_and_ignore_cookies(self):
        for path in ["/a.jpg", "/b.jpg", "/c.jpg"]:
            for host in (FARM, RF):
                self.assertEqual(photo_reader.download(host, path, self.pool), ("image/jpeg", JPEG))
        self.assertEqual([s.host for s in self.sockets], [FARM, photo_reader.FARM_STORAGE, RF])
        self.assertEqual(len(self.requests), 9)
        for host, path, data in self.requests:
            self.assertEqual(path.startswith(photo_reader.FARM_BUCKET), host == photo_reader.FARM_STORAGE)
            self.assertNotIn(b"Cookie:", data)
            self.assertNotIn(b"Authorization:", data)
        self.pool.close()
        self.assertTrue(all(s.closed for s in self.sockets))

    def test_server_closed_or_idle_connection_replaced_before_get(self):
        self.assertTrue(photo_reader.download(RF, "/a", self.pool))
        self.sockets[0].ended = True
        self.assertTrue(photo_reader.download(RF, "/b", self.pool))
        with patch("photo_reader.MAX_IDLE_SECONDS", 0):
            self.assertTrue(photo_reader.download(RF, "/c", self.pool))
        self.assertEqual(len(self.sockets), 3)
        self.assertTrue(self.sockets[0].closed and self.sockets[1].closed)
        self.assertEqual(len(self.requests), 3)

    def test_chunked_and_empty_redirect_are_fully_consumed(self):
        def chunked(host, path):
            if host == FARM:
                return ConnectionTests.reply(host, path).replace(b"Length: 4\r\n\r\nnext", b"Length: 0\r\n\r\n")
            return (b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\n"
                    b"Transfer-Encoding: chunked\r\n\r\n9\r\n" + JPEG + b"\r\n0\r\n\r\n")

        self.reply = chunked
        for path in ["/a", "/b"]:
            self.assertEqual(photo_reader.download(FARM, path, self.pool), ("image/jpeg", JPEG))
        self.assertEqual(len(self.sockets), 2)

    def test_short_body_not_cached_or_sent_to_recognition(self):
        self.reply = lambda *_: OK.replace(b"Length: 9", b"Length: 11")
        with tempfile.TemporaryDirectory() as work:
            reader = photo_reader.PhotoReader(Path(work))
            reader.connections.context = self.pool.context
            reader.index["test"] = (RF, "/test")
            with patch.object(reader, "submit") as submit:
                try:
                    self.assertIsNone(reader.get("test"))
                    self.assertIsNone(reader.get("test"))
                    self.assertEqual(reader.sources[RF].keys(), [])
                    submit.assert_not_called()
                    self.assertEqual(len(self.requests), 1)
                finally:
                    reader.close()

    def test_failed_keep_alive_is_not_retried_and_incomplete_body_is_discarded(self):
        # Даже корректное окончание JPEG не компенсирует нехватку байтов по Content-Length.
        responses = iter([OK, b"", OK.replace(b"Length: 9", b"Length: 11"),
                          OK.replace(b"200 OK", b"200 OK\r\nConnection: close")])
        self.reply = lambda *_: next(responses)
        self.assertTrue(photo_reader.download(RF, "/a", self.pool))
        with self.assertRaises(http.client.RemoteDisconnected):
            photo_reader.download(RF, "/b", self.pool)
        self.assertIsNone(photo_reader.download(RF, "/c", self.pool))
        self.assertTrue(photo_reader.download(RF, "/d", self.pool))
        self.assertEqual([p for _, p, _ in self.requests], ["/a", "/b", "/c", "/d"])
        self.assertEqual(len(self.sockets), 3)
        self.assertTrue(all(s.closed for s in self.sockets))

    def test_parallel_reads_use_distinct_connections_and_do_not_reopen_after_shutdown(self):
        started = threading.Barrier(3)
        resume = threading.Event()

        def blocked(*_):
            started.wait(timeout=3)
            resume.wait(timeout=3)
            return OK

        self.reply = blocked
        with ThreadPoolExecutor(2) as workers:
            jobs = [workers.submit(photo_reader.download, RF, path, self.pool) for path in ("/a", "/b")]
            started.wait(timeout=3)
            self.pool.close()
            resume.set()
            self.assertTrue(all(job.result() == ("image/jpeg", JPEG) for job in jobs))
        with self.assertRaises(OSError):
            photo_reader.download(RF, "/c", self.pool)
        self.assertEqual(len(self.sockets), 2)
        self.assertTrue(all(s.closed for s in self.sockets))
