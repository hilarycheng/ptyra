"""Fake process/clock coverage for deterministic soak lifecycle reporting."""
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import soak
from soak_session import Session


class Fake:
    def __init__(self, failure=None, cleanup=True):
        self.time = 0
        self.actions = []
        self.failure = failure
        self.cleaned = False
        self.cleanup = cleanup

    def start(self):
        if self.failure == "start":
            raise RuntimeError("must not copy payload into report")

    def action(self, name, deadline):
        self.actions.append(name)
        self.time += 1
        if self.failure == "timeout":
            raise TimeoutError("payload")
        if self.failure == "crash":
            raise RuntimeError("payload")

    def sample(self):
        return {"time": self.time, "fd_count": 5, "children": 5}

    def failure_metadata(self):
        return {"stage": "wait_for_request", "sequence": len(self.actions)}

    def close(self):
        self.cleaned = True
        return self.cleanup


class Runner(unittest.TestCase):
    def test_repeatable_and_cleanup(self):
        first, second = Fake(), Fake()
        report = soak.run(first, 20, 196, clock=lambda: first.time)
        again = soak.run(second, 20, 196, clock=lambda: second.time)
        self.assertEqual(first.actions, second.actions)
        self.assertEqual(report, again)
        self.assertTrue(first.cleaned)
        self.assertEqual(report["status"], "RECORDED")
        self.assertTrue(all(value["status"] == "EXERCISED" for value in report["scenarios"].values()))

    def test_failure_timeout_stop_and_unrun(self):
        for failure in ("start", "timeout", "crash"):
            fake = Fake(failure)
            report = soak.run(fake, 20, 1, clock=lambda: fake.time)
            self.assertEqual(report["status"], "ERROR")
            self.assertTrue(fake.cleaned)
            self.assertNotIn("payload", str(report))
            self.assertTrue(any(v["status"] == "NOT RUN" for v in report["scenarios"].values()))
        fake = Fake()
        report = soak.run(fake, 20, 1, clock=lambda: fake.time, stopped=lambda: len(fake.actions) == 2)
        self.assertEqual(report["status"], "STOPPED")
        self.assertTrue(fake.cleaned)
        fake = Fake(cleanup=False)
        self.assertEqual(soak.run(fake, 1, 1, clock=lambda: fake.time)["status"], "ERROR")

    def test_sample_retention_is_bounded(self):
        fake = Fake()
        report = soak.run(fake, 5000, 1, clock=lambda: fake.time)
        self.assertEqual(len(report["samples"]), 4096)
        self.assertEqual(report["sample_count"], 5001)

    def test_startup_readiness_retries_only_while_sway_is_alive(self):
        session = Session(Path("/unused"), 2)
        self.addCleanup(session.temporary.cleanup)
        sway = Mock()
        sway.poll.return_value = None
        with patch.object(session, "ipc", side_effect=[RuntimeError(), "{}"]) as ipc:
            session.wait_for_compositor(sway)
            self.assertEqual(ipc.call_count, 2)
        sway.poll.return_value = 1
        with self.assertRaises(RuntimeError):
            session.wait_for_compositor(sway)

    def test_failure_metadata_and_minute_progress(self):
        failed = Fake("timeout")
        report = soak.run(failed, 20, 1, clock=lambda: failed.time)
        self.assertEqual(report["failure"]["stage"], "wait_for_request")
        self.assertEqual(report["failure"]["sequence"], 1)
        active = Fake()
        updates = []
        report = soak.run(active, 125, 1, clock=lambda: active.time,
                          progress=lambda seconds, count: updates.append((seconds, count)))
        self.assertEqual(updates, [(60, 60), (120, 120)])
        self.assertEqual(report["operations"], 125)

    def test_one_resize_dispatches_to_all_workloads_before_waiting(self):
        session = Session(Path("/unused"), 3)
        self.addCleanup(session.temporary.cleanup)
        session.pids = [100, 101, 102]
        requested = []
        def request(pid, action):
            self.assertEqual(action, "size")
            requested.append(pid)
            return pid
        def completed(pid, sequence):
            self.assertEqual(requested, session.pids)
            self.assertEqual(pid, sequence)
            return {"columns": 80, "rows": 24}
        with (patch.object(session, "english"), patch.object(session, "ipc"),
              patch.object(session, "request", request), patch.object(session, "completed", completed),
              patch.object(session, "children", return_value=session.pids), patch("soak_session.time.sleep")):
            session.action("resize", session.deadline)


if __name__ == "__main__":
    unittest.main()
