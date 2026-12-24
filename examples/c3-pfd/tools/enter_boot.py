"""Request the development PFD's ROM downloader without writing flash."""
import argparse
import re
import time


def receive(port, pattern, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        line = port.read_until(b'\n', 512)
        if line.endswith(b'\n'):
            match = re.fullmatch(pattern, line.rstrip(b'\r\n'))
            if match:
                return match
    raise TimeoutError("No matching PFD reply. Check firmware, port and serial ownership.")


def request(port, check=False):
    # A leading delimiter discards a stale partial line. Only the PFD
    # firmware answering this request receives the confirmation.
    for attempt in range(2):
        port.write(b'\nPFD/1 BOOT?\n')
        try:
            ticket = receive(port, rb'PFD/1 READY ([0-9a-f]{8})', 2).group(1)
            break
        except TimeoutError:
            if attempt:
                raise
    if check:
        return ticket
    port.write(b'PFD/1 ENTER ' + ticket + b'\n')
    receive(port, b'PFD/1 ROM ' + ticket, 4)
    return ticket


def start_app(port):
    # Release the BOOT strap before pulsing EN. On this USB bridge,
    # toggling RTS while DTR is still asserted can leave the C3 in ROM.
    port.dtr = False
    port.rts = True
    time.sleep(0.1)
    port.reset_input_buffer()
    port.rts = False
    receive(port, rb'PFD_START RGB565 240x320 .*', 5)


def main():
    import serial

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('port', help='Explicit USB-UART port connected to the C3')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--run', action='store_true', help='Reset out of ROM and verify PFD startup')
    mode.add_argument('--check', action='store_true', help='Check the listener without confirming')
    args = parser.parse_args()
    port = serial.Serial(port=None, baudrate=115200, timeout=0.4, write_timeout=1, exclusive=True)
    port.port = args.port
    # On the LCKFB USB bridge, deasserting DTR and RTS in
    # sequence on open can pulse EN. Keep the pyserial defaults.
    # A query can be lost if another monitor just reset the board.
    try:
        port.open()
        with port:
            port.reset_input_buffer()
            if args.run:
                start_app(port)
                print('PFD application started')
                return
            ticket = request(port, args.check)
    except (OSError, serial.SerialException) as exc:
        raise SystemExit(str(exc)) from exc
    status = 'PFD listener ready' if args.check else 'PFD acknowledged ROM entry'
    print(status, 'ticket', ticket.decode('ascii'))


if __name__ == '__main__':
    main()
