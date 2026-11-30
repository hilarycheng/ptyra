"""Run inside PtySession: actual terminfo, dircolors, ls and Vim defaults."""
import curses
import os
from pathlib import Path
import pty
import select
import time
import subprocess
import tempfile

curses.setupterm()
assert curses.tigetnum('colors') == 256
assert curses.tigetnum('pairs') == 32767
for index in range(256):
    for cap, base, bright, extended in [('setaf', 30, 90, 38), ('setab', 40, 100, 48)]:
        code = str(base + index) if index < 8 else str(bright + index - 8) if index < 16 else f'{extended};5;{index}'
        assert curses.tparm(curses.tigetstr(cap), index) == f'\x1b[{code}m'.encode()
assert os.environ['COLORTERM'] == 'truecolor'
assert b"LS_COLORS='';" not in subprocess.check_output(['dircolors', '-b'])
with tempfile.TemporaryDirectory(prefix='ptyra-colors-') as tmp:
    root = Path(tmp)
    (root / 'directory').mkdir()
    env = os.environ | {'HOME': tmp, 'XDG_CONFIG_HOME': tmp, 'LS_COLORS': ''}
    # Clear user initialization; this fixture checks terminal detection, not user vimrc.
    for name in ('VIMINIT', 'EXINIT', 'VIM', 'VIMRUNTIME', 'DISPLAY', 'WAYLAND_DISPLAY'):
        env.pop(name, None)
    output = subprocess.check_output(['ls', '--color=always', '-d', str(root / 'directory')], env=env)
    assert b'\x1b[' in output
    result = root / 'result'
    script = root / 'probe.vim'
    script.write_text("call writefile([&background, &t_Co, string(exists('g:syntax_on'))], '" + str(result) + "')\nqa!\n")
    master, slave = pty.openpty()
    try:
        child = subprocess.Popen(['vim', '-X', '-N', '-u', 'DEFAULTS', '-i', 'NONE', '-n', '-S', str(script)],
                                 env=env, stdin=slave, stdout=slave, stderr=slave)
        try:
            deadline = time.monotonic() + 12
            while child.poll() is None:
                assert time.monotonic() < deadline, 'headless Vim startup timed out'
                if select.select([master], [], [], 0.05)[0]:
                    os.read(master, 8192)
            assert child.returncode == 0
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()
    finally:
        os.close(master)
        os.close(slave)
    expected = 'dark' if os.environ['COLORFGBG'].endswith(';0') else 'light'
    assert result.read_text().splitlines() == [expected, '256', '1'], result.read_text()
print('color profile PASS')
