"""Check compiled capability expansion with real ncurses, without a system install."""
import curses
curses.setupterm()
assert curses.tigetflag('bce') == 1
for name, expected in {
    'civis': b'\x1b[?25l', 'cnorm': b'\x1b[?25h',
    'smso': b'\x1b[7m', 'rmso': b'\x1b[27m',
    'smul': b'\x1b[4m', 'rmul': b'\x1b[24m',
    'sitm': b'\x1b[3m', 'ritm': b'\x1b[23m',
    'dim': b'\x1b[2m', 'invis': b'\x1b[8m',
    'dl1': b'\x1b[M', 'ich1': b'\x1b[@', 'dch1': b'\x1b[P',
    'home': b'\x1b[H', 'sc': b'\x1b7', 'rc': b'\x1b8',
    'el1': b'\x1b[1K', 'ht': b'\t', 'cbt': b'\x1b[Z',
}.items():
    assert curses.tigetstr(name) == expected, name
for top, bottom in [(0, 5), (1, 4)]:
    assert curses.tparm(curses.tigetstr('csr'), top, bottom) == f'\x1b[{top+1};{bottom+1}r'.encode()
for name, suffix in [('il', 'L'), ('dl', 'M'), ('indn', 'S'), ('rin', 'T'),
                     ('ich', '@'), ('dch', 'P'), ('ech', 'X')]:
    for count in [1, 2, 99]:
        assert curses.tparm(curses.tigetstr(name), count) == f'\x1b[{count}{suffix}'.encode(), name
for name, suffix in [('hpa', 'G'), ('vpa', 'd')]:
    for position in [0, 2, 99]:
        assert curses.tparm(curses.tigetstr(name), position) == f'\x1b[{position+1}{suffix}'.encode(), name
print('terminfo operations PASS')
