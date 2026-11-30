"""Compose in a native Settings field on the private Sway/Fcitx5 test session."""
import re
import subprocess

from native_runtime import u32, wait_until


def check_settings_ime(root, env, node, keyboard, app_log, cursor_rect, remote, toggle):
    if remote() == "2":
        toggle()
    wait_until(lambda: remote() == "1")
    keyboard.text("echo '")
    manager = keyboard.bind("zwlr_virtual_pointer_manager_v1")
    pointer = keyboard.allocate()
    keyboard.send(manager, 0, u32(0, pointer))
    try:
        before = app_log().count(".disable()")
        keyboard.send(pointer, 1, u32(0, 390, 270, 800, 600))
        keyboard.send(pointer, 4)
        keyboard.sync()
        wait_until(lambda: re.search(r"wl_pointer@\d+\.enter,", app_log()))
        for pressed in [1, 0]:
            keyboard.send(pointer, 2, u32(0, 273, pressed))
            keyboard.send(pointer, 4)
        keyboard.sync()
        wait_until(lambda: app_log().count(".disable()") > before)
        before = app_log().count("set_content_type(0, 0)")
        keyboard.tap(28)  # Settings.
        keyboard.tap(28)  # Edit font_family.
        keyboard.sync()
        wait_until(lambda: app_log().count("set_content_type(0, 0)") > before)
        wait_until(lambda: "set_cursor_rectangle(" in app_log().rsplit("set_content_type(0, 0)", 1)[1])
        original = cursor_rect()
        keyboard.tap(14)  # Clear the selected initial value.
        keyboard.sync()
        wait_until(lambda: cursor_rect()[0] < original[0] and cursor_rect()[1] == original[1])
        x, y, cw, ch = cursor_rect()
        rect, window = node["rect"], node["window_rect"]
        area = f'{rect["x"] + window["x"] + x},{rect["y"] + window["y"] + y} {cw * 4}x{ch}'

        def field_pixels():
            ppm = subprocess.check_output(["grim", "-g", area, "-t", "ppm", "-"], env=env)
            return ppm.split(b"\n", 3)[3]

        toggle()
        wait_until(lambda: remote() == "2")
        empty = field_pixels()
        before = app_log().count("preedit_string")
        keyboard.text("a")
        wait_until(lambda: app_log().count("preedit_string") > before)
        wait_until(lambda: field_pixels() != empty)
        assert cursor_rect() == (x, y, cw, ch)
        from native_ime import cangjie_commit_count
        before = cangjie_commit_count(app_log())
        keyboard.tap(57)
        keyboard.sync()
        wait_until(lambda: cangjie_commit_count(app_log()) > before)
        wait_until(lambda: cursor_rect() == (x + 2 * cw, y, cw, ch))
        toggle()
        wait_until(lambda: remote() == "1")
        before = app_log().count("set_content_type(0, 13)")
        keyboard.tap(1)  # Cancel the field edit.
        keyboard.tap(1)  # Close Settings.
        keyboard.sync()
        wait_until(lambda: app_log().count("set_content_type(0, 13)") > before)
        proof = root / "settings-shell"
        keyboard.text("' > " + str(proof))
        keyboard.tap(28)
        keyboard.sync()
        wait_until(proof.exists)
        assert proof.read_bytes() == b"\n"
    finally:
        keyboard.send(pointer, 8)
        keyboard.sync()
    print("PASS: visible Settings preedit, field candidate anchor, exactly one Cangjie commit and clean PTY")
