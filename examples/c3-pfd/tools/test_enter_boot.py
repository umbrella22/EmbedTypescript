import unittest
from unittest.mock import patch
from enter_boot import request, start_app


class Console:
    def __init__(self, *replies):
        self.replies = iter(replies)
        self.sent = []

    def write(self, data):
        self.sent.append(data)

    def read_until(self, delimiter, limit):
        return next(self.replies, b'')


class Handshake(unittest.TestCase):
    def test_confirm(self):
        c = Console(b'noise\n', b'PFD/1 READY 0012abcd\r\n',
                    b'PFD/1 ROM 00000000\n', b'PFD/1 ROM 0012abcd\n')
        request(c)
        self.assertEqual(c.sent, [b'\nPFD/1 BOOT?\n', b'PFD/1 ENTER 0012abcd\n'])

    def test_check_only(self):
        c = Console(b'PFD/1 READY 01234567\n')
        request(c, check=True)
        self.assertEqual(c.sent, [b'\nPFD/1 BOOT?\n'])

    @patch('enter_boot.time.monotonic', side_effect=range(10))
    def test_unrecognized(self, _):
        c = Console(b'PFD/1 READY 0000\n', b'PFD/1 READY abcd1234', b'prefix PFD/1 READY 01234567\n')
        with self.assertRaises(TimeoutError):
            request(c)
        self.assertEqual(c.sent, [b'\nPFD/1 BOOT?\n'] * 2)

    @patch('enter_boot.time.monotonic', side_effect=range(10))
    def test_delayed_listener(self, _):
        c = Console(b'', b'PFD/1 READY 01234567\n')
        self.assertEqual(request(c, check=True), b'01234567')
        self.assertEqual(c.sent, [b'\nPFD/1 BOOT?\n'] * 2)

    @patch('enter_boot.time.monotonic', side_effect=range(10))
    def test_missing_ack_no_retries(self, _):
        c = Console(b'PFD/1 READY 01234567\n', b'PFD/1 ROM 12345678\n')
        with self.assertRaises(TimeoutError):
            request(c)
        self.assertEqual(len(c.sent), 2)

    @patch('enter_boot.time.sleep')
    def test_release_boot_then_reset(self, sleep):
        events = []

        class Bridge(Console):
            def __setattr__(self, name, value):
                if name in ('rts', 'dtr'):
                    events.append((name, value))
                super().__setattr__(name, value)

            def reset_input_buffer(self):
                events.append('drain')

        bridge = Bridge(b'PFD_START RGB565 240x320 SPI=20000000 rows=16 target_us=33333\r\n')
        start_app(bridge)
        self.assertEqual(events, [('dtr', False), ('rts', True), 'drain', ('rts', False)])
        sleep.assert_called_once_with(0.1)
        self.assertEqual(bridge.sent, [])
