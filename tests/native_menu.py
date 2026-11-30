"""Exercise the native context menu with an owned compositor and a raw PTY."""
import os
from pathlib import Path
import re
import select
import shlex
import subprocess
import sys
import termios
import time
import tty


def record_input(root):
    original = termios.tcgetattr(0)
    tty.setraw(0)
    try:
        modes = [('local', b''), ('reported', b'\x1b[?1000h\x1b[?1006h')]
        if os.environ.get('PTYRA_TEST_SETTINGS'):
            modes.append(('settings', b'\x1b[?1000l\x1b[?1006l'))
        for mode, sequence in modes:
            path = root / mode
            os.write(1, sequence + b'\x1b[?25l\x1b[2J\x1b[H\x1b[6n')
            deadline = time.monotonic() + 30
            received = bytearray()
            while not received.endswith(b'R'):
                assert time.monotonic() < deadline
                if select.select([0], [], [], 0.1)[0]:
                    received.extend(os.read(0, 128))
            assert received == b'\x1b[1;1R'
            path.with_suffix('.ready').touch()
            received.clear()
            # The final b is sent with the menu closed, after all prior events.
            while not received.endswith(b'b'):
                assert time.monotonic() < deadline and len(received) < 4096
                if select.select([0], [], [], 0.1)[0]:
                    received.extend(os.read(0, 4096))
            pending = path.with_suffix('.pending')
            pending.write_bytes(received)
            pending.replace(path.with_suffix('.result'))
    finally:
        os.write(1, b'\x1b[?1000l\x1b[?1006l\x1b[?25h')
        termios.tcsetattr(0, termios.TCSAFLUSH, original)


def check_menu(root, env, keyboard, wait_until, u32):
    command = shlex.join(['python3', str(Path(__file__).resolve()), str(root)])
    keyboard.text(command)
    keyboard.tap(28)
    keyboard.sync()
    manager = keyboard.bind('zwlr_virtual_pointer_manager_v1')
    pointer = keyboard.allocate()
    keyboard.send(manager, 0, u32(0, pointer))
    keyboard.send(pointer, 1, u32(0, 390, 270, 800, 600))
    keyboard.send(pointer, 4)
    keyboard.sync()

    def right_click():
        for state in [1, 0]:
            keyboard.send(pointer, 2, u32(0, 273, state))
            keyboard.send(pointer, 4)
        keyboard.sync()

    def pixels():
        # This area contains the click and excludes the strip, border and shell prompt.
        ppm = subprocess.check_output(['grim', '-g', '380,265 150x70', '-t', 'ppm', '-'], env=env)
        return ppm.split(b'\n', 3)[3]

    def keys(*codes):
        for code in codes:
            keyboard.tap(code)
        keyboard.sync()

    def settings():
        right_click()
        keys(28)  # Open Settings.

    def edit(value):
        keys(28)
        for i, part in enumerate(value.split('+')):
            if i:
                keyboard.modifiers(1)
                keys(13)  # Plus on the US test keymap.
                keyboard.modifiers(0)
            keyboard.text(part)
        keys(28)

    def apply():
        # Home + 33 fields reaches Apply independently of any later footer actions.
        keys(102, *([108] * 33), 28)

    try:
        for mode in ['local', 'reported']:
            path = root / mode
            wait_until(path.with_suffix('.ready').exists)
            baseline = pixels()
            wait_until(lambda: pixels() == baseline)
            if mode == 'reported':
                right_click()  # This pair belongs to the application.
                keyboard.modifiers(1)
                keyboard.sync()
            right_click()
            keyboard.modifiers(0)
            keyboard.sync()
            wait_until(lambda: sum(a != b for a, b in zip(pixels(), baseline)) > 200)
            keyboard.tap(108)  # Arrow Down
            keyboard.key(30)   # Hold A across Escape and its release.
            keyboard.tap(1)
            keyboard.sync()
            wait_until(lambda: pixels() == baseline)
            keyboard.key(30, False)
            keyboard.tap(48)
            keyboard.sync()
            wait_until(path.with_suffix('.result').exists)
            data = path.with_suffix('.result').read_bytes()
            if mode == 'local':
                assert data == b'b', data
            else:
                assert re.fullmatch(rb'\x1b\[<2;(\d+);(\d+)M\x1b\[<2;\1;\2mb', data), data
        if os.environ.get('PTYRA_TEST_SETTINGS'):
            path = root / 'settings'
            wait_until(path.with_suffix('.ready').exists)
            config = (root / 'test.toml').read_bytes()
            baseline = pixels()
            settings()
            wait_until(lambda: pixels() != baseline)
            keys(108)  # font_size
            edit('999')
            apply()    # Validation returns the selection to the invalid field.
            edit('18.5')
            keys(102, 108, 108, 108)  # bindings.copy
            edit('F2')
            apply()
            keys(1)
            keys(60)  # New Copy consumes F2.
            keyboard.modifiers(5)
            keys(30)  # Old Ctrl+Shift+A reaches the PTY.
            keyboard.modifiers(0)
            settings()
            keys(102, 108, 108, 108)
            edit('F3')
            keys(107, 28)  # Cancel.
            keys(60, 61)   # F2 still belongs to Copy. F3 belongs to the PTY.
            settings()
            keys(108)
            edit('14')
            keys(102, 108, 108, 108)
            edit('Ctrl+Shift+a')
            apply()
            keys(1, 48)
            wait_until(path.with_suffix('.result').exists)
            data = path.with_suffix('.result').read_bytes()
            assert data == b'\x01\x1bORb', data
            assert (root / 'test.toml').read_bytes() == config
            print('PASS: Settings validates and selects the invalid field, applies shortcuts, cancels edits and preserves config bytes')
    finally:
        keyboard.modifiers(0)
        keyboard.send(pointer, 8)
        keyboard.sync()
    print('PASS: right-click ownership, Shift override, visible menu, Escape restoration and exact PTY bytes')


if __name__ == '__main__':
    record_input(Path(sys.argv[1]))
