"""100005-MOB-0081 offline checks, no handset or server."""
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import unittest
import urllib.error
from unittest.mock import Mock, patch

import effector_update as ota

OLD = b"""[INIT] JR510 NODES: SD HOST 10
[INIT] REMOTE UPDATE ON WITH THE TEST KEYS
[UPDATER] SLOT B, VERSION 30; THE NEWER RECORD: SLOT B CONFIRMED, FLOOR 1"""
NEW = b"""[INIT] JR510 NODES: SD HOST 10
[INIT] REMOTE UPDATE ON
[INIT] LAUNCH: MANIFEST 1111111111111111 KEY x VERIFIED, 63 IMAGES CHECKED; SLOT A ON TRIAL
[UPDATER] SLOT A ON TRIAL, VERSION 31; THE NEWER RECORD: SLOT A NOT CONFIRMED, FLOOR 1
[INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT
[UPDATER] RECORD MIND/BOOT0 SEQUENCE 71: SLOT A, FALLBACK B, 0 TRIES, CONFIRMED, FLOOR 1
[UPDATER] SLOT A CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL BOOT"""


WIFI = b"""[  0.125] usb_serial(9) [USB_NET] JR510 ACM ETHERNET V1
[  0.300] usb_serial(9) [USB_NET] LINK false TX=0 RX=0 DROP=0
[ 12.444] wcn_wifi(13) [WCN_WIFI] W8: PEER AND BOTH KEYS CONFIRMED
[ 13.000] netstack(19) [NETSTACK] DHCP 192.0.2.2/24 GATEWAY 192.0.2.1 DNS 0.0.0.0 ON CARD 2
[ 13.001] netstack(19) [NETSTACK] DEFAULT ROUTE: CARD 2
[ 15.002] init(1) [INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT"""


class Update(unittest.TestCase):
    def test_two_confirmed_boot_forms(self):
        self.assertEqual(ota.current(OLD, 31), "B")
        self.assertEqual(ota.current(NEW, 32), "A")
        for log in (OLD.replace(b"ON", b"OFF"), OLD.replace(b"B CONFIRMED", b"A CONFIRMED"),
                    NEW.split(b"[UPDATER] SLOT A CONFIRMED")[0], OLD.replace(b"JR510", b"other")):
            with self.assertRaises(ValueError):
                ota.current(log, 32)
        with self.assertRaises(ValueError):
            ota.current(OLD, 30)

    def test_ring_evidence(self):
        ota.check_boot(NEW, "A", 31, "1"*16, "B")
        for word in (b"1111", b"VERSION 31", b"FALLBACK B", b"0 TRIES", b"SERVER ACCEPTED", b"SEQUENCE"):
            with self.assertRaises(ValueError):
                ota.check_boot(NEW.replace(word, b"?"), "A", 31, "1"*16, "B")

    def test_wrong_upload_never_requests_update(self):
        client = Mock(agent="poco")
        client.ring.return_value = OLD
        client.call.side_effect = [{"available_bytes": 4}, dict(sha256="bad", size=4)]
        with self.assertRaises(ValueError):
            ota.submit(client, b"test", 31, "B", "a"*64)
        self.assertEqual(client.call.call_count, 2)
        self.assertTrue(client.call.call_args.args[0].startswith("files?"))

    def test_short_or_unreported_space_never_uploads(self):
        for space in (None, [], {}, {"available_bytes": 3}, {"available_bytes": -1},
                      {"available_bytes": "4"}, {"available_bytes": True}, {"available_bytes": 4.0}):
            with self.subTest(space=space):
                client = Mock(agent="poco")
                client.ring.return_value = OLD
                client.call.return_value = space
                reason = "need 4 bytes, 3 available" if space == {"available_bytes": 3} else "invalid"
                with self.assertRaisesRegex(ValueError, reason):
                    ota.submit(client, b"test", 31, "B", "a"*64)
                client.call.assert_called_once_with("artifacts?limit=1")

    def test_exact_space_allows_one_verified_upload_and_one_update(self):
        client = Mock(agent="poco")
        client.ring.return_value = OLD
        art = dict(id="file", sha256="a"*64, size=4, metadata={"truncated": False})
        client.call.side_effect = [{"available_bytes": 4}, art, "accepted"]
        self.assertEqual(ota.submit(client, b"test", 31, "B", "a"*64), "accepted")
        check, upload, operation = client.call.call_args_list
        self.assertEqual(check.args, ("artifacts?limit=1",))
        self.assertTrue(upload.args[0].startswith("files?"))
        self.assertEqual(upload.args[1], b"test")
        self.assertEqual(operation.args[0], "operations")
        self.assertEqual(operation.args[1]["artifact_id"], "file")

    @patch.object(ota.time, "sleep")
    def test_delayed_wifi_heartbeat_revalidates_without_reposting(self, sleep):
        client = Mock(agent="poco")
        client.ready.side_effect = ["boot1", "boot1", ota.PhoneNotReady(), "boot1", "boot1"]
        client.ring.return_value = OLD + b"\n" + WIFI
        art = dict(id="file", sha256="a"*64, size=4, metadata={"truncated": False})
        client.call.side_effect = [{"available_bytes": 4}, art, "accepted"]
        self.assertEqual(ota.submit(client, b"test", 31, "B", "a"*64, "wifi"), "accepted")
        sleep.assert_called_once_with(3)
        self.assertEqual(client.ring.call_count, 2)
        self.assertEqual([c.args[0].split("?")[0] for c in client.call.call_args_list],
                         ["artifacts", "files", "operations"])

    @patch.object(ota.time, "sleep")
    def test_recovered_wifi_needs_same_boot_slot_and_route(self, sleep):
        good = OLD + b"\n" + WIFI
        for observed, ring, final in (("boot2", good, "boot2"), ("boot1", OLD, "boot1"),
                                      ("boot1", good.replace(b"SLOT B", b"SLOT A"), "boot1"),
                                      ("boot1", good, "boot2")):
            client = Mock()
            client.ready.side_effect = [ota.PhoneNotReady(), observed, final]
            client.ring.return_value = ring
            with self.assertRaises(ValueError):
                ota.after_upload(client, "boot1", 31, "B", "wifi")
            client.call.assert_not_called()

    @patch.object(ota.time, "sleep")
    def test_retry_only_wifi_readiness_within_budget(self, sleep):
        for via, boot, fault in (("usb", "b", ota.PhoneNotReady()), ("wifi", None, ota.PhoneNotReady()),
                                 ("wifi", "b", ValueError("another operation is active"))):
            client = Mock()
            client.ready.side_effect = fault
            with self.assertRaises(ValueError):
                ota.after_upload(client, boot, 31, "B", via)
            sleep.assert_not_called()
        client.ready.side_effect = ota.PhoneNotReady()
        with patch.object(ota.time, "monotonic", side_effect=[10, 11, 83]), self.assertRaises(ota.PhoneNotReady):
            ota.after_upload(client, "boot1", 31, "B", "wifi")
        sleep.assert_called_once_with(3)
        client.ring.assert_not_called()

    def test_busy_or_queued_operation_is_not_a_missed_heartbeat(self):
        client = Mock(agent="bench")
        peer = dict(id="bench", platform="mindcore", hostname="POCO", online=True,
                    operations_ready=True, busy=False, boot_id="boot1")
        for state, error in ((dict(peer, busy=True, online=False), "phone busy"),
                             (peer, "another operation is active")):
            client.call.side_effect = [{"endpoints": [state]}, {"total": 1}]
            with self.assertRaisesRegex(ValueError, error) as caught:
                ota.Client.ready(client)
            self.assertNotIsInstance(caught.exception, ota.PhoneNotReady)
        client.call.side_effect = [{"endpoints": [dict(peer, online=False)]}]
        with self.assertRaises(ota.PhoneNotReady):
            ota.Client.ready(client)

    def test_server_can_still_refuse_upload_after_space_check(self):
        for code, error, reason in ((507, ValueError, "HTTP 507"), (403, urllib.error.HTTPError, "403")):
            with self.subTest(code=code):
                client = Mock(agent="poco")
                client.ring.return_value = OLD
                client.call.side_effect = [{"available_bytes": 8},
                                           urllib.error.HTTPError("files", code, "refused", {}, None)]
                with self.assertRaisesRegex(error, reason):
                    ota.submit(client, b"test", 31, "B", "a"*64)
                self.assertEqual(client.call.call_count, 2)
                self.assertTrue(client.call.call_args.args[0].startswith("files?"))

    def test_bind_and_resume(self):
        client = Mock(agent="poco")
        client.ring.return_value = NEW
        op = dict(id="o", agent_id="poco", kind="update_agent", parameters=dict(size=4, version=31, sha256="a"*64))
        client.wait.return_value = dict(op, result=dict(exit_code=0, stdout="updated 31, slot A confirmed"))
        ota.confirm(client, op, 31, "B", "a"*64, "1"*16, 4)
        client.call.assert_not_called()
        for change in (dict(kind="exec"), dict(agent_id="other"), dict(parameters=dict(op["parameters"], version=32))):
            with self.assertRaises(ValueError):
                ota.confirm(client, dict(op, **change), 31, "B", "a"*64, "1"*16, 4)
        client.wait.return_value["result"]["stdout"] = "fell back"
        with self.assertRaises(ValueError):
            ota.confirm(client, op, 31, "B", "a"*64, "1"*16, 4)

    def test_only_a_confirmed_boot_reports_the_post_update_ring_operation(self):
        client = object.__new__(ota.Client)
        client.agent = "poco"
        op = dict(id="update", agent_id="poco", kind="update_agent", parameters=dict(size=4, version=31, sha256="a"*64))
        done = dict(op, result=dict(exit_code=0, stdout="updated 31, slot A confirmed"))
        ring = dict(id="post.123_ok", agent_id="poco", kind="collect_logs", parameters=dict(path="ring"))
        client.call = Mock(return_value=ring)
        client.wait = Mock(side_effect=[done, ring] * 4)
        client.ring_bytes = Mock(side_effect=[NEW, OLD, ValueError("bad ring"), NEW])
        args = (client, op, 31, "B", "a"*64, "1"*16, 4)
        with patch("builtins.print") as output:
            ota.confirm(*args)
            output.assert_any_call("Confirmed boot ring operation: post.123_ok", flush=True)
            output.reset_mock()
            for error in ("manifest", "bad ring"):
                with self.assertRaisesRegex(ValueError, error):
                    ota.confirm(*args)
            self.assertIsNone(client.last_ring_id)
            ring["id"] = "bad\nvalue"
            ota.confirm(*args)
            self.assertFalse(any("ring operation:" in str(call) for call in output.call_args_list))

    def test_wifi_route_needs_real_station_events_and_no_relay(self):
        log = WIFI
        ota.check_route(log, "wifi", trial=True)
        lines = log.splitlines()
        for i in range(len(lines)):
            with self.assertRaises(ValueError):
                ota.check_route(b"\n".join(lines[:i] + lines[i+1:]), "wifi", trial=True)
        for bad in (log.replace(b"false", b"true"), log.replace(b"wcn_wifi(13)", b"shell(1)"),
                    log.replace(b"GATEWAY 192.0.2.1", b"GATEWAY 0.0.0.0"),
                    log.replace(b"CARD 2", b"CARD 0"), b"\n".join(lines[:3]+lines[4:]+lines[3:4]),
                    log+b"\n[ 16.0] netstack(19) [NETSTACK] CARD 2 LINK DOWN: ADDRESS DROPPED",
                    log+b"\n[ 16.0] netstack(19) [NETSTACK] DEFAULT ROUTE: NONE",
                    lines[1].replace(b"false", b"true")+b"\n"+log):
            with self.assertRaises(ValueError):
                ota.check_route(bad, "wifi", trial=True)
        with self.assertRaises(ValueError):
            ota.check_route(log, "usb")

    def test_unplugged_boot_without_a_link_transition_needs_the_whole_first_minute(self):
        launch = b"[ 0.020] init(1) [INIT] LAUNCH: MANIFEST 1111111111111111 KEY x VERIFIED, 63 IMAGES CHECKED; SLOT A ON TRIAL"
        relay = b"[ 0.060] init(1) [INIT] JR510 DWC2 NODE 9 FOR USB ETHERNET, LINK OFF"
        serial = b"[ 0.070] init(1) [INIT] STARTED usb_serial PID=9"
        header, _, keys, lease, route, heartbeat = WIFI.splitlines()
        radio = b"[ 1.124] init(1) [INIT] STARTED wcn_wifi PID=13"
        stack = b"[ 2.300] init(1) [INIT] STARTED netstack PID=19"
        card = b"[ 2.340] netstack(19) [NETSTACK] CARD 0 READY, WAITING FOR DHCP"
        tally = (b"[ 60.001] netstack(19) [NETSTACK] CARD 0 IN THE LAST MINUTE: "
                 b"0 FRAMES TAKEN, 0 REFUSED, 0 UNANSWERED, 6 WITH THE LINK DOWN, "
                 b"0 VISITS PASSED OVER (2000 MS IN 5 S), 30 MS CARD IPC, 12 MS INTERFACE")
        lines = [launch, relay, serial, header, radio, stack, card, keys, lease, route, heartbeat, tally]
        log = b"\n".join(lines)
        longer = log + b"\n" + tally.replace(b"60.001", b"120.300")
        ota.check_route(log, "wifi", trial=True)
        ota.check_route(longer, "wifi")
        ota.check_route(longer, "wifi", trial=True)
        with self.assertRaises(ValueError):
            ota.check_route(log, "usb")
        for i in range(len(lines)):
            with self.subTest(missing=i), self.assertRaises(ValueError):
                ota.check_route(b"\n".join(lines[:i] + lines[i+1:]), "wifi", trial=True)
        for old, new in ((b"init(1)", b"init(2)"), (b"PID=9", b"PID=3"), (b"usb_serial(9)", b"shell(9)"),
                         (b"netstack(19)", b"netstack(2)"), (b"wcn_wifi(13)", b"wcn_wifi(12)"),
                         (b"60.001", b"59.999"), (b"LINK OFF", b"LINK ON"), (b"6 WITH", b"0 WITH"),
                         (b"0 FRAMES", b"1 FRAMES"), (b"0 REFUSED", b"1 REFUSED"), (b"0 UNANSWERED", b"1 UNANSWERED"),
                         (b"DEFAULT ROUTE: CARD 2", b"DEFAULT ROUTE: CARD 0"), (b"MS INTERFACE", b"MS INTER")):
            with self.subTest(rejected=old), self.assertRaises(ValueError):
                ota.check_route(longer.replace(old, new, 1), "wifi", trial=True)
        for event in (b"usb_serial(9) [USB_NET] JR510 ACM ETHERNET V1",
                      b"usb_serial(9) [USB_NET] LINK true TX=1 RX=0 DROP=0",
                      b"init(1) [INIT] usb_serial RESTARTED PID=23", b"init(1) [INIT] netstack PID=19 EXITED",
                      b"netstack(19) [NETSTACK] CARD 0 LINK UP, WAITING FOR DHCP",
                      b"netstack(19) [NETSTACK] DEFAULT ROUTE: CARD 0",
                      b"netstack(19) [NETSTACK] DHCP lease ON CARD 0"):
            for index, at in ((9, b"13.000"), (11, b"30.000")):
                with self.subTest(event=event, index=index), self.assertRaises(ValueError):
                    ota.check_route(b"\n".join(lines[:index] + [b"[ " + at + b"] " + event] + lines[index:]), "wifi", trial=True)
        for bad in (longer.replace(tally + b"\n", b""), longer.replace(b"120.300", b"180.300"),
                    longer.replace(b"120.300", b"60.300"), longer.replace(b"120.300] netstack(19)", b"120.300] netstack(12)"),
                    longer.replace(b"120.300] netstack(19)", b"120.300] shell(19)"),
                    longer.replace(b"60.001", b"61.001").replace(b"120.300", b"61.000"),
                    log + b"\n[ 62.124] init(1) [INIT] STARTED wcn_wifi PID=23"):
            with self.assertRaises(ValueError):
                ota.check_route(bad, "wifi")

    def test_wireless_route_expires_before_the_next_default_is_logged(self):
        keys, lease, route = WIFI.splitlines()[2:5]
        for event in (b"netstack(19) [NETSTACK] CARD 2 LEASE OF 192.0.2.2 ENDED AFTER 20 S, ITS LINK UP",
                      b"netstack(19) [NETSTACK] CARD 2 OUT OF USE BY OPERATOR",
                      b"netstack(19) [NETSTACK] EVERY CARD OUT OF USE BY POLICY",
                      b"netstack(19) [NETSTACK] CARD 2 LINK DOWN AGAIN, STILL HELD",
                      b"wlan(3) [WLAN] LINK DOWN: LOST", b"wlan(3) [WLAN] THE RADIO HAS NOT ANSWERED FOR 8 S",
                      b"init(1) [INIT] WCN STOPPED (REASON 3)", b"wcn_wifi(13) [WCN_WIFI] W8: AUTHENTICATION"):
            with self.subTest(event=event):
                stale = WIFI + b"\n[ 16.000] " + event
                for tail in ([], [route], [keys, lease], [keys, route, lease]):
                    with self.assertRaises(ValueError):
                        ota.check_route(b"\n".join([stale] + tail), "wifi")
                ota.check_route(b"\n".join([stale, keys, lease, route]), "wifi")
        ota.check_route(WIFI + b"\n[ 16.000] netstack(19) [NETSTACK] CARD 0 LEASE OF 192.0.2.3 ENDED", "wifi")

    def test_usb_reconnect_needs_another_route_selection(self):
        header = WIFI.splitlines()[0]
        up = b"[ 2.803] usb_serial(9) [USB_NET] LINK true TX=0 RX=0 DROP=0"
        route = b"[ 3.059] netstack(17) [NETSTACK] DEFAULT ROUTE: CARD 0"
        for stop in (b"usb_serial(9) [USB_NET] LINK false TX=1 RX=1 DROP=0",
                     b"netstack(17) [NETSTACK] CARD 0 LINK DOWN: ADDRESS DROPPED",
                     b"netstack(17) [NETSTACK] CARD 0 LEASE OF 192.0.2.2 ENDED",
                     b"netstack(17) [NETSTACK] CARD 0 OUT OF USE BY POLICY"):
            stale = b"\n".join([header, up, route, b"[ 4.001] " + stop])
            for tail in ([], [up], [route, up]):
                with self.assertRaises(ValueError):
                    ota.check_route(b"\n".join([stale] + tail), "usb")
            ota.check_route(b"\n".join([stale, up, route]), "usb")
        with self.assertRaises(ValueError):
            ota.check_route(b"\n".join([header, up.split(b" TX")[0], route]), "usb")

    def test_route_changed_during_upload_without_losing_the_heartbeat(self):
        good = OLD + b"\n" + WIFI
        for end in (good + b"\n[ 20.000] usb_serial(9) [USB_NET] LINK true TX=1 RX=1 DROP=0",
                    good + b"\n[ 20.000] netstack(19) [NETSTACK] CARD 2 OUT OF USE BY OPERATOR",
                    good.replace(b"SLOT B", b"SLOT A")):
            client = Mock(agent="bench")
            client.ready.return_value = "boot1"
            client.ring.side_effect = [good, end]
            client.call.side_effect = [dict(available_bytes=4), dict(id="file", size=4, sha256="a"*64, metadata={"truncated": False})]
            with self.assertRaises(ValueError):
                ota.submit(client, b"test", 31, "B", "a"*64, "wifi")
            self.assertEqual([c.args[0].split("?")[0] for c in client.call.call_args_list], ["artifacts", "files"])

    def test_failed_ring_diagnoses_health_once_without_upload_or_reboot(self):
        for why in ("io", "journal"):
            client = object.__new__(ota.Client)
            client.agent = "bench"
            client.ready = Mock(return_value="boot1")
            ring = dict(id="ring", agent_id="bench", kind="collect_logs")
            health = dict(id="health", agent_id="bench", kind="health_check")
            result = dict(error="journal", exit_code=1,
                          stdout="unhealthy: private; the agent's journal cannot be written (REWRITE: Replace(OpenNew, Io)): private")
            client.call = Mock(side_effect=[ring, dict(ring, status="failed", result=dict(error=why)), health,
                                            dict(health, status="failed", result=result)])
            with self.assertRaisesRegex(ota.RingFailure, "REWRITE/OpenNew") as error:
                ota.submit(client, b"data", 31, "B", "a"*64, "usb")
            self.assertNotIn("private", str(error.exception))
            self.assertEqual([c.args[1]["kind"] for c in client.call.call_args_list if len(c.args) > 1],
                             ["collect_logs", "health_check"])
            self.assertIsNone(client.last_ring_id)

    def test_failed_delivery_diagnoses_the_same_boot_once_without_replay(self):
        op = dict(id="u", agent_id="bench", kind="update_agent", status="queued",
                  parameters=dict(size=4, version=31, sha256="a"*64))
        health = dict(id="health", agent_id="bench", kind="health_check")
        result = dict(error="journal", exit_code=1,
                      stdout="unhealthy: the agent's journal cannot be written (RECOVERY: Replace(WriteNew, Io)): private")
        art = dict(id="file", sha256="a"*64, size=4, metadata={"truncated": False})
        for why in ("io", "journal"):
            client = object.__new__(ota.Client)
            client.agent = "bench"
            client.ready = Mock(return_value="boot1")
            client.ring = Mock(return_value=OLD + b"\n" + WIFI)
            failed = dict(op, status="failed", result=dict(error=why, stdout="private"))
            client.call = Mock(side_effect=[{"available_bytes": 4}, art, op, failed, health,
                                            dict(health, status="failed", result=result), failed])
            args = (31, "B", "a"*64)
            self.assertEqual(ota.submit(client, b"data", *args, "wifi"), op)
            with self.assertRaisesRegex(ota.UpdateFailure, "RECOVERY/WriteNew/Io") as exc:
                ota.confirm(client, op, *args, "1"*16, 4)
            self.assertNotIn("private", str(exc.exception))
            with self.assertRaisesRegex(ota.UpdateFailure, f"failed: {why}$"):
                ota.confirm(client, op, *args, "1"*16, 4)
            self.assertEqual([c.args[1]["kind"] for c in client.call.call_args_list if c.args[0] == "operations"],
                             ["update_agent", "health_check"])
            self.assertEqual(client.ring.call_count, 2)

    def test_failed_delivery_never_diagnoses_an_unbound_or_different_boot(self):
        op = dict(id="u", agent_id="bench", kind="update_agent",
                  parameters=dict(size=4, version=31, sha256="a"*64))
        failed = dict(op, status="failed", result=dict(error="io"))
        for source, item in [(None, failed), (("other", "boot1"), failed), (("u", "boot1"), failed),
                             (("u", "boot1"), dict(failed, parameters=dict(op["parameters"], size=5))),
                             (("u", "boot1"), dict(failed, agent_id="other")),
                             (("u", "boot1"), dict(failed, status="denied"))]:
            client = object.__new__(ota.Client)
            client.agent = "bench"
            client.submission = source
            client.ready = Mock(return_value="boot2")
            client.call = Mock(return_value=item)
            with self.assertRaises(ValueError) as exc:
                ota.confirm(client, op, 31, "B", "a"*64, "1"*16, 4)
            self.assertNotIn("journal", str(exc.exception))
            client.call.assert_called_once_with("operations?id=u")

    def test_only_known_journal_fields_are_reported_during_recovery(self):
        for detail, expected in (
            ("REWRITE: Replace(OpenNew, Io)", "REWRITE/OpenNew/Io"),
            ("REWRITE: Replace(OpenNew, NotFound)", "REWRITE/OpenNew/NotFound"),
            ("RECOVERY: Replace(ReadOld, Io)", "RECOVERY/ReadOld/Io"),
            ("RECOVERY: Replace(ReadOld, NotFound)", "RECOVERY/ReadOld/NotFound"),
            ("RECOVERY: Replace(WriteEmpty, Io)", "RECOVERY/WriteEmpty/Io"),
            ("RECOVERY: Replace(ReadNew, Io)", "RECOVERY/ReadNew/Io"),
            ("RECOVERY: Replace(CheckNew, Conflict)", "RECOVERY/CheckNew/Conflict"),
            ("RECOVERY: Replace(ReadFinal, NotFound)", "RECOVERY/ReadFinal/NotFound"),
            ("RECOVERY: Replace(CheckFinal, Conflict)", "RECOVERY/CheckFinal/Conflict"),
            ("RECOVERY: Replace(CheckFinal, ConflictExtra)", "RECOVERY/CheckFinal"),
            ("RECOVERY: Replace(ReadOldExtra, Io)", "RECOVERY"),
            ("RECOVERY: Replace(FlushNew, Io)", "RECOVERY/FlushNew/Io"),
            ("RECOVERY: Replace(OpenNew, NotFoundExtra)", "RECOVERY/OpenNew"),
            ("RECOVERY: Replace(RemoveOld, private)", "RECOVERY/RemoveOld"),
            ("RECOVERY: Journal(Conflict)", "RECOVERY/Journal(Conflict)"),
            ("RECOVERY: Journal(ConflictExtra)", "RECOVERY"),
            ("RECOVERY: Bounds", "RECOVERY/Bounds"),
            ("RECOVERY: Io", "RECOVERY/Io"),
            ("RECOVERY: private", "RECOVERY"),
            ("other: private", "unknown step"),
        ):
            line = f"unhealthy: private; the agent's journal cannot be written ({detail}): private"
            with self.subTest(detail=detail):
                result = dict(error="journal", exit_code=1, stdout=line)
                self.assertEqual(ota.journal_step(result), expected)
                self.assertIsNone(ota.journal_step(dict(result, stdout="healthy: " + line)))

    def test_failure_does_not_import_health_from_another_boot_or_endpoint(self):
        client = object.__new__(ota.Client)
        client.agent = "bench"
        client.ring = Mock(side_effect=ota.RingFailure("ring failed"))
        health = dict(id="health", agent_id="bench", kind="health_check")
        result = dict(error="journal", exit_code=1,
                      stdout="unhealthy: the agent's journal cannot be written (OPEN: Io)")
        self.assertEqual(ota.journal_step(result), "OPEN")
        for other in (dict(result, error="io"), dict(result, exit_code=0), dict(result, stdout="private")):
            self.assertIsNone(ota.journal_step(other))
        for before, after, agent in (("other", "other", "bench"), ("boot1", "other", "bench"), ("boot1", "boot1", "other")):
            client.ready = Mock(side_effect=[before, after])
            client.call = Mock(side_effect=[health, dict(health, status="failed", agent_id=agent, result=result)])
            with self.assertRaises(ota.RingFailure) as error:
                ota.source_ring(client, "boot1")
            self.assertNotIn("OPEN", str(error.exception))
            if before != "boot1":
                client.call.assert_not_called()

    def test_preflight_no_bundle_no_upload(self):
        args = ["effector_update.py", "--preflight", "--agent", "bench", "--key", "unused", "--version", "31",
                "--via", "wifi", "--from-slot", "B"]
        with patch.object(ota, "Client") as factory, patch.object(ota.sys, "argv", args), patch("builtins.print") as output:
            client = factory.return_value
            client.ready.return_value = "boot1"
            client.ring.return_value = OLD + b"\n" + WIFI
            ota.main()
            client.ring.assert_called_once()
            client.call.assert_not_called()
            self.assertIn("No upload", output.call_args.args[0])
            client.ready.side_effect = ["boot1", "boot2"]
            with self.assertRaisesRegex(ValueError, "boot changed"):
                ota.main()
            client.call.assert_not_called()

    def test_usb_preflight_checks_a_saved_receipt_and_a_live_route(self):
        early, live = self.usb_pair()
        client = Mock()
        client.ready.return_value = "mind-boot-7"
        client.ring.return_value = live
        client.ring_bytes.return_value = early
        with self.assertRaisesRegex(ValueError, "--boot-ring"):
            ota.preflight(client, 32, "A", "usb")
        client.call.assert_not_called()
        self.assertEqual(ota.preflight(client, 32, "A", "usb", "receipt"), "mind-boot-7")
        client.call.assert_called_once_with("operations?id=receipt")
        client.ring.return_value = live + b"[10.000] netstack(5) [NETSTACK] DEFAULT ROUTE: CARD 2"
        with self.assertRaisesRegex(ValueError, "no renewed live USB"):
            ota.after_upload(client, "mind-boot-7", 32, "A", "usb", "receipt")
        self.assertEqual(client.ring_bytes.call_count, 2)

    def test_wireless_route_cannot_outlive_the_driver_or_a_new_attempt(self):
        relay = b"[ 0.12] usb_serial(9) [USB_NET] JR510 ACM ETHERNET V1\n"
        relay += b"[ 0.14] usb_serial(9) [USB_NET] LINK false TX=0 RX=0 DROP=0\n"
        keys = b"[ 25.60] wcn_wifi(13) [WCN_WIFI] W8: PEER AND BOTH KEYS CONFIRMED\n"
        lease = b"[ 30.21] netstack(19) [NETSTACK] DHCP 192.0.2.2/24 GATEWAY 192.0.2.1 DNS 0.0.0.0 ON CARD 2\n"
        route = b"[ 85.62] netstack(19) [NETSTACK] DEFAULT ROUTE: CARD 2\n"
        heartbeat = b"[ 86.00] init(1) [INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT"
        for msg in (b"SESSION STOPPED DURING LINK UP Transport", b"HTT TX FAILED, RESET REQUIRED",
                    b"LINK DOWN DELIVERED", b"MODEM ENDED DURING LINK UP", b"NO RANDOM INPUT DURING LINK UP",
                    b"AUTHENTICATION"):
            stop = b"[ 54.27] wcn_wifi(13) [WCN_WIFI] W8: " + msg + b"\n"
            stale = relay + keys + lease + stop
            with self.assertRaises(ValueError):
                ota.check_route(stale + route, "wifi")
            with self.assertRaises(ValueError):
                ota.check_route(stale + keys + route + heartbeat, "wifi", trial=True)
            ota.check_route(stale + keys + lease + route, "wifi")
            ota.check_route(relay + keys + lease + stop.replace(b"wcn_wifi(13)", b"shell(42)") + route, "wifi")

    def test_relay_reopens_but_never_counts_as_wireless(self):
        log = b"""[ 0.211] usb_serial(9) [USB_NET] JR510 ACM ETHERNET V1
[ 2.803] usb_serial(9) [USB_NET] LINK true TX=0 RX=0 DROP=0
[ 3.059] netstack(17) [NETSTACK] DEFAULT ROUTE: CARD 0
[ 5.172] init(1) [INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT
[ 336.627] usb_serial(9) [USB_NET] LINK false TX=1 RX=1 DROP=0
[ 336.994] netstack(17) [NETSTACK] DEFAULT ROUTE: NONE"""
        with self.assertRaises(ValueError):
            ota.check_route(log, "usb", trial=True)
        log += b"\n[ 340.025] usb_serial(9) [USB_NET] LINK true TX=1 RX=1 DROP=0"
        log += b"\n[ 340.999] netstack(17) [NETSTACK] DEFAULT ROUTE: CARD 0"
        ota.check_route(log, "usb", trial=True)
        client = Mock()
        client.ready.return_value = "boot1"
        client.ring.return_value = OLD+b"\n"+log
        with self.assertRaises(ValueError):
            ota.submit(client, b"test", 31, "B", "a"*64, "wifi")
        client.call.assert_not_called()

    def usb_pair(self):
        identity = b"effector(3) EFFECTOR: BOOT ID mind-boot-7 (NATIVE CONTRACT 1.6)"
        first = [b"usb_serial(9) [USB_NET] JR510 ACM ETHERNET V1", identity]
        for line in NEW.splitlines():
            first.append((b"init(1) " if line.startswith(b"[INIT]") else b"updater(2) ") + line)
        early = b"".join(b"[ 1.000] " + line + b"\n" for line in first)
        live = (b"[ 8.000] " + identity + b"\n[ 8.001] usb_serial(9) [USB_NET] LINK true TX=1 RX=1 DROP=0"
                b"\n[ 9.000] netstack(5) [NETSTACK] DEFAULT ROUTE: CARD 0\n")
        return early, live

    def test_rollover_uses_the_same_boot_and_fresh_cable_events(self):
        early, live = self.usb_pair()
        ota.check_usb_continuity(early, live, "mind-boot-7", "A", 32)
        for loss in (b"LEASE OF 192.0.2.2 ENDED", b"OUT OF USE BY OPERATOR", b"HAS NO LEASE OF ITS ADDRESS"):
            with self.assertRaises(ValueError):
                ota.check_usb_continuity(early, live + b"[10.000] netstack(5) [NETSTACK] CARD 0 " + loss,
                                         "mind-boot-7", "A", 32)
        for stale in (early.replace(b"boot-7", b"boot-9"), early.replace(b"updater(2)", b"shell(2)"),
                      early.replace(b"VERSION 31", b"VERSION 30"), early.replace(b"FALLBACK B", b"FALLBACK A"),
                      early.replace(b"ON THE DISK", b"NOT ON DISK"), early + early):
            with self.assertRaises(ValueError):
                ota.check_usb_continuity(stale, live, "mind-boot-7", "A", 32)
        for bad in (live.replace(b"boot-7", b"boot-8"), live.replace(b"effector(", b"other("),
                    live.replace(b"usb_serial(9)", b"usb_serial(10)"), live.replace(b"true", b"false"),
                    live.replace(b"9.000", b"7.000"), live.replace(b"CARD 0", b"CARD 2"),
                    live + b"[10.000] netstack(5) [NETSTACK] CARD 0 LINK DOWN",
                    live + b"[10.000] usb_serial(9) [USB_NET] LINK false TX=1 RX=1 DROP=0",
                    live + b"[10.000] updater(2) [UPDATER] SLOT A, VERSION 33", early + live):
            with self.assertRaises(ValueError):
                ota.check_usb_continuity(early, bad, "mind-boot-7", "A", 32)

    def test_unrelated_or_truncated_ring_is_refused(self):
        agent = Mock(agent="bench")
        raw = b"ring"
        agent.call.return_value = raw
        art = dict(agent_id="bench", id="file", operation_id="prior", name="ring.log",
                   size=len(raw), sha256=hashlib.sha256(raw).hexdigest())
        result = dict(artifact=art, exit_code=0, truncated=False)
        op = dict(id="prior", agent_id="bench", kind="collect_logs", parameters=dict(path="ring"),
                  result=result, status="completed")
        self.assertEqual(ota.Client.ring_bytes(agent, op, "prior"), raw)
        for invalid in (dict(op, agent_id="other"), dict(op, parameters=dict(path="boot")),
                        dict(op, result=dict(result, truncated=True)),
                        dict(op, result=dict(result, artifact=dict(art, operation_id="other"))),
                        dict(op, result=dict(result, artifact=dict(art, sha256="0"*64)))):
            with self.assertRaises(ValueError):
                ota.Client.ring_bytes(agent, invalid, "prior")

    def test_rollover_cannot_authorize_wireless_or_outlive_a_reboot(self):
        early, live = self.usb_pair()
        for path in ("wifi", None):
            client = Mock()
            with self.assertRaises(ValueError):
                ota.submit(client, b"test", 32, "A", "a"*64, path, "prior")
            client.call.assert_not_called()
        client = Mock(agent="poco")
        client.ring_bytes.return_value = early
        client.ring.return_value = live
        client.ready.side_effect = ["mind-boot-7", "mind-boot-7", "mind-boot-8"]
        client.call.side_effect = [{}, {"available_bytes": 4}, dict(size=4, sha256="a"*64, metadata={"truncated": False})]
        with self.assertRaisesRegex(ValueError, "boot changed during upload"):
            ota.submit(client, b"test", 32, "A", "a"*64, "usb", "prior")
        self.assertEqual(client.call.call_count, 3)

    def test_no_redirect(self):
        with self.assertRaises(ValueError):
            ota.NoRedirect().redirect_request(None, None, 302, "", {}, "https://example.com/")

    def test_timestamp_preflight(self):
        held = (b"[ 2.851] updater(29) [UPDATER] TIMESTAMP VERSION 148 OF CHANNEL stable "
                b"FROM system/updater/timestamp, TAKEN BEFORE\n")

        def bundle(version):
            r = ota.release
            body = r.timestamp_bytes("stable", "a"*64, "2030-01-01T00:00:00Z", version)
            stream = ota.io.BytesIO()
            with ota.zipfile.ZipFile(stream, "w") as z:
                z.writestr("timestamps/stable", body + r.signature_lines(body, [r.TEST_TIMESTAMP_SEED]))
            return stream.getvalue()

        stale = bundle(1)
        client = Mock(agent="phone")
        client.ring.return_value = held + OLD
        with self.assertRaisesRegex(ValueError, "stable timestamp 1 below handset 148"):
            ota.submit(client, stale, 31, "B", "a"*64)
        client.call.assert_not_called()
        for n in (148, 149):
            ota.check_timestamp(bundle(n), held)
        for log in (OLD, held.replace(b"stable", b"other"), held.replace(b"updater(", b"shell(")):
            ota.check_timestamp(stale, log)

        early, live = self.usb_pair()
        client.ready.return_value = "mind-boot-7"
        client.ring.return_value = live
        client.ring_bytes.return_value = held + early
        with self.assertRaisesRegex(ValueError, "below handset 148"):
            ota.submit(client, stale, 32, "A", "b"*64, "usb", "receipt")
        client.call.assert_called_once_with("operations?id=receipt")

        client = Mock(agent="phone")
        client.ready.return_value = "mind-boot-7"
        client.ring.side_effect = [OLD + b"\n" + WIFI, held + OLD + b"\n" + WIFI]
        client.call.side_effect = [{"available_bytes": len(stale)},
                                   dict(size=len(stale), sha256="a"*64, metadata={"truncated": False})]
        with self.assertRaisesRegex(ValueError, "below handset 148"):
            ota.submit(client, stale, 31, "B", "a"*64, "wifi")
        self.assertEqual(client.call.call_count, 2)
        self.assertTrue(client.call.call_args.args[0].startswith("files?"))

    def test_signed_arm64_release(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            vol = root / "arm"
            (vol / "EFI/BOOT").mkdir(parents=True)
            (vol / "EFI/BOOT/BOOTAA64.EFI").write_bytes(b"MZ")
            for name in ("kernel", "init", "updater", "usb_serial", "netstack", "effector", "effector_gw"):
                (vol / (name+".elf")).write_bytes(b"usb-net " + name.encode())
            r = ota.release
            text = r.sm.sign_volume(vol, r.sm.TEST_SEED, ("c"*40, "test", "d"*64), version=7)
            stage = r.stage(7, root/"stage", {"aarch64": vol})
            r.publish(stage, root/"server")
            r.bundle(root/"server", root/"bundle")
            raw = (root/"bundle").read_bytes()
            self.assertEqual(ota.verify(raw, 7), hashlib.sha256(text).hexdigest()[:16])
            with self.assertRaises(ValueError):
                ota.verify(raw, 7, "wifi")
            for content, version in ((raw, 8), (raw+b"extra", 7), (raw.replace(b"usb-net init", b"xsb-net init"), 7)):
                with self.assertRaises((ValueError, ota.zipfile.BadZipFile)):
                    ota.verify(content, version)


if __name__ == "__main__":
    unittest.main()
