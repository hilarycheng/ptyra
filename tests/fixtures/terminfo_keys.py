"""Exercise ncurses key decoding using the PTY session's private compiled entry."""
import curses
import os
import pty
import select
import time

curses.setupterm()
keys = [('kcuu1', curses.KEY_UP), ('kcud1', curses.KEY_DOWN),
        ('kcub1', curses.KEY_LEFT), ('kcuf1', curses.KEY_RIGHT),
        ('khome', curses.KEY_HOME), ('kend', curses.KEY_END),
        ('kich1', curses.KEY_IC), ('kdch1', curses.KEY_DC),
        ('kpp', curses.KEY_PPAGE), ('knp', curses.KEY_NPAGE),
        ('kbs', curses.KEY_BACKSPACE), ('kcbt', curses.KEY_BTAB),
        ('kent', curses.KEY_ENTER)]
keys += [('kf' + str(i), curses.KEY_F0 + i) for i in range(1, 13)]
pid, fd = pty.fork()
if pid == 0:
    def check(screen):
        screen.keypad(True)
        screen.timeout(2000)
        for name, expected in keys:
            screen.refresh()
            os.write(1, b'READY')
            assert screen.getch() == expected, name
    try:
        curses.wrapper(check)
    except BaseException:
        os._exit(1)
    os._exit(0)
try:
    for name, _ in keys:
        output = b''
        deadline = time.monotonic() + 3
        while b'READY' not in output:
            assert time.monotonic() < deadline, name
            if select.select([fd], [], [], .05)[0]:
                output += os.read(fd, 4096)
                assert len(output) < 65536
        sequence = curses.tigetstr(name)
        assert sequence, name
        assert os.write(fd, sequence) == len(sequence)
    _, status = os.waitpid(pid, 0)
    pid = None
    assert status == 0
finally:
    os.close(fd)
    if pid is not None:
        os.kill(pid, 9)
        os.waitpid(pid, 0)
print('terminfo keys PASS')
