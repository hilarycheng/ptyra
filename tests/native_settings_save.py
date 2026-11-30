"""Save and retry through native Settings on an isolated compositor and config path."""
import json
import re
import subprocess
import tomllib

from native_runtime import nodes, u32, wait_until


def check_settings_save(root, env, keyboard, binary, ipc):
    env = dict(env, XDG_CONFIG_HOME=str(root / "unselected-config"), WAYLAND_DEBUG="1")
    manager = keyboard.bind("zwlr_virtual_pointer_manager_v1")
    pointer = keyboard.allocate()
    keyboard.send(manager, 0, u32(0, pointer))
    keyboard.sync()

    def keys(*codes):
        for code in codes:
            keyboard.tap(code)
        keyboard.sync()

    def open_settings():
        for pressed in [1, 0]:
            keyboard.send(pointer, 2, u32(0, 273, pressed))
            keyboard.send(pointer, 4)
        keyboard.sync()
        keys(28)

    def edit(value):
        keys(28)
        keyboard.text(value)
        keys(28)

    def save_after_edit(path, original):
        keys(107, 103)  # End selects Cancel. Up selects Save.
        if original is not None:
            external = original + b"# outside edit\n"
            path.write_bytes(external)
            keys(28, 1)
            # A real Shell acknowledgement orders the previous Save before our disk check.
            checked = root / "save-checked"
            keyboard.text("echo checked > " + str(checked))
            keys(28)
            wait_until(checked.exists)
            assert path.read_bytes() == external, "Save replaced an externally modified file"
            path.write_bytes(original)
            open_settings()
            edit("Headless Mono")
            keys(107, 103)
        keys(28)
        wait_until(lambda: path.exists() and path.read_bytes() != original)

    ipc("workspace number 2")
    try:
        for first_save in [False, True]:
            folder = root / ("first save" if first_save else "existing config")
            folder.mkdir(mode=0o700)
            path = folder / "custom.toml"
            original = None
            if not first_save:
                original = (b"# Keep this header\nfont_size = 14.0 # keep size note\n"
                            b"clipboard_bytes = 65536 # unchanged limit\n"
                            b"[bindings]\ncopy='Ctrl+Shift+a' # original shortcut\n")
                path.write_bytes(original)
                path.chmod(0o600)
            log = folder / "wayland.log"
            with log.open("w") as output:
                app = subprocess.Popen([binary, "--config", str(path)], env=env, stdout=output, stderr=output)
            try:
                wait_until(lambda: any(n.get("pid") == app.pid and n.get("focused")
                                       for n in nodes(json.loads(ipc("-t", "get_tree")))), seconds=30)
                keyboard.send(pointer, 1, u32(0, 390, 270, 800, 600))
                keyboard.send(pointer, 4)
                keyboard.sync()
                wait_until(lambda: re.search(r"wl_pointer@\d+\.enter,", log.read_text()))
                open_settings()
                if not first_save:
                    keys(108)  # font_size
                    edit("17.5")
                    keys(107, 103, 103, 28)  # Apply
                    keys(1)
                    assert path.read_bytes() == original
                    open_settings()
                edit("Headless Mono")  # font_family
                if first_save:
                    assert not path.exists()
                save_after_edit(path, original)
                saved = path.read_bytes()
                config = tomllib.loads(saved.decode())
                assert config["font_family"] == "Headless Mono", config
                if not first_save:
                    assert config["font_size"] == 17.5
                    assert config["bindings"]["copy"] == "Ctrl+Shift+a"
                    for fragment in [b"# Keep this header", b"# keep size note",
                                     b"clipboard_bytes = 65536 # unchanged limit",
                                     b"copy='Ctrl+Shift+a' # original shortcut"]:
                        assert fragment in saved, saved
                keys(1)
                keyboard.text("exit")
                keys(28)
                assert app.wait(timeout=5) == 0
            finally:
                if app.poll() is None:
                    app.terminate()
                    app.wait(timeout=5)
    finally:
        keyboard.send(pointer, 8)
        keyboard.sync()
        ipc("workspace number 1")
    assert not (root / "unselected-config/ptyra/config.toml").exists()
    print("PASS: explicit Save to --config, applied and draft fields, comments, external conflict, retry and first creation")
