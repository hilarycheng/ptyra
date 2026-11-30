"""Check the native SSH query UI in an isolated session with observable terminfo lookups."""
import shlex
import subprocess

from native_runtime import u32, wait_until


def check_ssh_query(root, env, keyboard):
    tools = root / "query-tools"
    tools.mkdir()
    calls = root / "lookup-calls"
    proceed = root / "release-lookup"
    infocmp = tools / "infocmp"
    infocmp.write_text("#!/bin/sh\nprintf '%s\\n' \"$1\" >> " + shlex.quote(str(calls)) +
                       "\nwhile [ ! -f " + shlex.quote(str(proceed)) + " ]; do sleep 0.05; done\n")
    infocmp.chmod(0o700)
    setup = root / "query-setup"
    ready = root / "query-ready"
    setup.write_text("export PATH=" + shlex.quote(str(tools)) + ":$PATH\n"
                     "printf '\\033[?25l'\ntouch " + shlex.quote(str(ready)) + "\n")
    keyboard.text(". " + str(setup))
    keyboard.tap(28)
    keyboard.sync()
    wait_until(ready.exists)
    manager = keyboard.bind("zwlr_virtual_pointer_manager_v1")
    pointer = keyboard.allocate()
    keyboard.send(manager, 0, u32(0, pointer))
    keyboard.send(pointer, 1, u32(0, 390, 270, 800, 600))
    keyboard.send(pointer, 4)
    keyboard.sync()
    wait_until(lambda: "Ptyra pointer: enter" in (root / "app.log").read_text())

    def keys(*codes):
        for code in codes:
            keyboard.tap(code)
        keyboard.sync()

    def preview():
        for pressed in [1, 0]:
            keyboard.send(pointer, 2, u32(0, 273, pressed))
            keyboard.send(pointer, 4)
        keyboard.sync()
        keys(108, 28, 28)  # SSH Session, then Check TERM.

    def pixels():
        return subprocess.check_output(["grim", "-t", "ppm", "-"], env=env, timeout=5)

    expected = ["ptyra", "xterm-256color", "xterm", "vt100"]
    try:
        preview()
        keys(1)
        cancelled = root / "query-cancelled"
        keyboard.text("echo cancelled > " + str(cancelled))
        keys(28)
        wait_until(cancelled.exists)
        assert not calls.exists(), "Opening the preview or cancelling ran the query"
        preview()
        keys(107, 103, 28)  # End, Up, Confirm.
        wait_until(lambda: calls.exists() and calls.read_text().splitlines() == expected[:1])
        pending = pixels()
        proceed.touch()
        wait_until(lambda: calls.read_text().splitlines() == expected)
        wait_until(lambda: pixels() != pending)
        # While Pending, End and Up selects an inert row. Only a parsed reply enables Check again.
        keys(107, 103, 28)
        keys(107, 103, 28)
        wait_until(lambda: calls.read_text().splitlines() == expected * 2)
        keys(1)
    finally:
        proceed.touch(exist_ok=True)
        keyboard.send(pointer, 8)
        keyboard.sync()
    print("PASS: native SSH preview and Cancel write nothing, Confirm queries four entries, reply enables a fresh query")
