"""只對私有、無視窗嘅 MSYS2 PTY 測試，唔接觸互動桌面。"""
import os
import subprocess as sp
import sys
import time
import threading
import unittest

def start(script, **kw):
    args = ["/", "/usr/bin/bash", "--noprofile", "--norc", "-c", script]
    return sp.Popen([sys.argv[1], "ptyra-1", "24", "80",
                     *["x" + s.encode().hex() for s in args]],
                    stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.PIPE,
                    creationflags=sp.CREATE_NO_WINDOW, **kw)

class Bridge(unittest.TestCase):
    def test_exit_status_and_tail(self):
        with start("printf tail; exit 37") as child:
            out,err=child.communicate(timeout=6)
            self.assertEqual((out,err,child.returncode),(b"tail",b"PTY1",37))

    def test_msys_bridge_preserves_bytes_under_backpressure(self):
        data = (b"\x00\x1b[31mPTY1\r\n" + "繁中".encode() + bytes(range(256))) * 8
        with start("stty raw -echo; printf R; dd bs=1 count=77 2>/dev/null; head -c "+str(len(data)-77)+"; head -c 262144 /dev/zero") as child:
            timer=threading.Timer(20,child.kill)
            timer.start()
            try:
                self.assertEqual(child.stderr.read(4), b"PTY1")
                self.assertEqual(child.stdout.read(1), b"R")
                for n in (1, 2, 3, 7, 64):
                    child.stdin.write(data[:n])
                    child.stdin.flush()
                    self.assertEqual(child.stdout.read(n), data[:n])
                    data = data[n:]
                time.sleep(.05)
                out, err = child.communicate(data,timeout=15)
                self.assertEqual(len(out),len(data)+262144)
                self.assertTrue(out == data + bytes(262144))
                self.assertEqual((child.returncode,err),(0,b""))
            finally:
                timer.cancel()
                child.kill()

if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0]],verbosity=2)
