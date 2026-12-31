"""Offline tests of the Windows ACM inventory and bridge lifetime."""
import json
import socket
from pathlib import Path
import subprocess
import unittest
from unittest.mock import Mock, patch
import windows_relay as relay


def device(**fields):
    return dict({"BusId": "1-2", "InstanceId": "USB\\VID_31EF&PID_4EE0\\enrolled",
                 "ClientIPAddress": None, "StubInstanceId": None}, **fields)


def reply(*rows):
    return json.dumps({"Devices": list(rows)}).encode()


class WindowsRelay(unittest.TestCase):
    def test_bridge_owns_both_socket_ends_and_reaps_children(self):
        popen = subprocess.Popen

        def child(command, **kwargs):
            if command[0] == "powershell.exe":
                proc = popen(["cat"], stdin=kwargs["stdin"], stdout=kwargs["stdout"])
            else:
                self.assertEqual(command[1], "--local-stream")
                self.assertEqual(kwargs["stdin"].family, socket.AF_UNIX)
                proc = popen(["cat"], **kwargs)
            children.append(proc)
            return proc

        children = []
        with patch.object(relay.subprocess, "Popen", side_effect=child), patch.object(relay, "monitor", side_effect=relay.WrongPort):
            with self.assertRaises(relay.WrongPort):
                relay.bridge(Mock(), Path("test"), "enrolled")
        self.assertEqual(len(children), 2)
        self.assertTrue(all(proc.poll() is not None for proc in children))

    def test_present_or_absent(self):
        self.assertTrue(relay.probe("1-2", "ENROLLED", Mock(return_value=reply(device()))))
        self.assertFalse(relay.probe("1-2.1", "enrolled", Mock(return_value=reply(device()))))

    def test_wrong_port_or_owner(self):
        for rows in ([device(), device()], [device(ClientIPAddress="attached")],
                     [device(StubInstanceId="exported")], [device(InstanceId="other")], [{"BusId": "1-2"}]):
            with self.subTest(rows=rows), self.assertRaises(relay.WrongPort):
                relay.probe("1-2", "enrolled", Mock(return_value=reply(*rows)))

    def test_invalid_arguments_do_not_query(self):
        query = Mock()
        for bus, serial in (("x", "ok"), ("1-2", ""), ("1-2", "a*")):
            with self.assertRaises(relay.WrongPort):
                relay.probe(bus, serial, query)
        query.assert_not_called()

    def test_inventory_failure_is_distinct_from_unplug(self):
        for value in (b"bad", b"{}", b'{"Devices":42}', OSError(), subprocess.CalledProcessError(1, "state"),
                      subprocess.TimeoutExpired("state", 10)):
            self.assertIsNone(relay.probe("1-2", "enrolled", Mock(side_effect=[value])))

    def test_timeouts_with_recovery_leave_the_same_connection_open(self):
        query = Mock(side_effect=[subprocess.TimeoutExpired("state", 10), reply(device()),
                                  b"bad", b"bad", reply(device()), reply()])
        relay.monitor(lambda: relay.probe("1-2", "enrolled", query), lambda: True, lambda _: None)
        self.assertEqual(query.call_count, 6)

    def test_fault_limit_and_definite_removal(self):
        for state, count in ((None, 3), (False, 1)):
            probe = Mock(return_value=state)
            relay.monitor(probe, lambda: True, lambda _: None)
            self.assertEqual(probe.call_count, count)

    def test_no_port_open_when_inventory_cannot_be_checked(self):
        connect = Mock()
        clock = iter((0, 0, 50, 119, 120))
        self.assertEqual(relay.supervise(lambda: None, connect, lambda: next(clock), lambda _: None), 1)
        connect.assert_not_called()

    def test_short_sessions_are_bounded(self):
        connect = Mock()
        self.assertEqual(relay.supervise(lambda: True, connect, lambda: 0, lambda _: None), 1)
        self.assertEqual(connect.call_count, 5)


if __name__ == "__main__":
    unittest.main()
