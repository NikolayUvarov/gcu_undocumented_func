"""100005-MOB-0045 and 100005-MOB-0065, redacted monitoring with a fake Effector."""
import json
import unittest
from unittest.mock import Mock

from poco_link import Timeline, observe


def row(t, body):
    return f"[ {t}.000] {body}\n".encode()


UP = row(1, "wcn_wifi(13) [WCN_WIFI] W8: PEER AND BOTH KEYS CONFIRMED")
LOST = row(2, "wlan(18) [WLAN] LINK DOWN: private-name")
STOP = row(2, "init(1) [INIT] WCN STOPPED (REASON 0), RESET THE MODEM BEFORE REUSE")
BOOT = "mind-boot-7"


class LinkTests(unittest.TestCase):
    def test_count_each_new_failure_once_in_its_direction(self):
        t = Timeline()
        send = row(1, "effector(36) EFFECTOR: LINK Send TlsTimeout")
        receive = row(2, "effector(36) EFFECTOR: LINK Receive Deadline")
        first = t.add(UP + send + receive)
        self.assertEqual(first["effector_failures"], {"send": 1, "receive": 1})
        self.assertEqual(first["events"][-2], dict(ms=1000, event="effector-failure",
                                                   direction="send", cause="TlsTimeout"))
        again = t.add(send + receive + receive)
        self.assertEqual(again["overlap"], 2)
        self.assertEqual(again["effector_failures"], {"send": 0, "receive": 1})
        self.assertEqual(t.add(send + receive + receive)["effector_failures"], {"send": 0, "receive": 0})

    def test_radio_completions_and_tcp_repeats_are_separate(self):
        radio = row(60, "wcn_wifi(13) [WCN_WIFI] W8: MINUTE 0 TX OK 162 NO ACK 26 BUSY 2693 OTHER 1 "
                        "LOST REPLIES 2 POSTED 188 DROP 4 POSTPONE 3")
        repeat = row(60, "netstack(19) [NETSTACK] CARD 2 IN THE LAST MINUTE: "
                         "34 TCP SEGMENTS SENT AGAIN, AFTER 31215 MS WITH NOTHING SENT")
        events = Timeline().add(radio + repeat)["events"]
        self.assertEqual(events, [
            dict(event="wcn-minute", ms=60000, minute=0, ack=162, no_ack=26, busy=2693, other=1,
                 lost_replies=2, posted=188, dropped=4, postponed=3),
            dict(event="card2-tcp-repeat", ms=60000, segments=34, idle_ms=31215)])
        for bad in (radio.replace(b"wcn_wifi", b"shell"), repeat.replace(b"CARD 2", b"CARD 0"),
                    radio.replace(b"POSTED 188", b"POSTED " + b"9" * 32), repeat.replace(b" MS", b" US")):
            self.assertEqual(Timeline().add(bad)["events"], [])

    def test_refuse_untrusted_failure_text_and_do_not_bridge_a_gap(self):
        t = Timeline()
        t.add(UP)
        bad = row(3, "shell(36) EFFECTOR: LINK Send TlsTimeout")
        bad += row(4, "effector(36) EFFECTOR: LINK Send Tls private")
        bad += row(4, "effector(36) EFFECTOR: LINK Receive private")
        record = t.add(bad)
        self.assertTrue(record["gap"])
        self.assertEqual(record["events"], [])
        self.assertNotIn("private", json.dumps(record))
        self.assertEqual(record["effector_failures"], {"send": 0, "receive": 0})

    def test_rollover_and_duplicate_time(self):
        t = Timeline()
        self.assertEqual(len(t.add(UP + LOST)["events"]), 2)
        out = t.add(LOST + STOP)
        self.assertEqual(out["overlap"], 1)
        self.assertFalse(out["gap"])
        self.assertEqual(out["events"], [dict(event="radio-stopped", ms=2000)])
        self.assertEqual(t.add(LOST + STOP)["events"], [])

    def test_uncovered_time_is_explicit(self):
        t = Timeline()
        t.add(UP)
        self.assertTrue(t.add(STOP)["gap"])

    def test_bad_or_ambiguous_order(self):
        for raw in (b"", b"junk\n", STOP + UP, UP, STOP):
            t = Timeline()
            t.add(LOST)
            with self.assertRaises(ValueError):
                t.add(raw)

    def test_no_network_names_addresses_or_untrusted_markers(self):
        sample = LOST + row(3, "shell(55) [WLAN] LINK UP: private-name")
        sample += row(4, "netstack(19) [NETSTACK] DHCP 192.0.2.1/24 GATEWAY 192.0.2.2 DNS 192.0.2.3 ON CARD 2")
        sample += row(5, "netstack(19) [NETSTACK] DEFAULT ROUTE: NONE")
        sample += row(6, "wcn_wifi(13) [WCN_WIFI] W8: CLEAR STOP FAILED, RESET REQUIRED")
        sample += row(7, "init(1) [INIT] THE EFFECTOR AGENT: no-network: TLS CONNECT")
        out = Timeline().add(sample)
        self.assertEqual([v["event"] for v in out["events"]],
                         ["station-down", "card2-dhcp", "default", "radio-reset-required", "agent-no-network"])
        self.assertEqual(out["events"][2]["card"], "none")
        self.assertNotIn("private", json.dumps(out))
        self.assertNotIn("192.0.", json.dumps(out))

    def test_separate_send_results_and_lease_window(self):
        start = "netstack(19) [NETSTACK] CARD 2 "
        counts = "2 FRAMES TAKEN, 1 REFUSED, 3 UNANSWERED, 4 WITH THE LINK DOWN"
        lease = "LEASE OF 192.0.2.88 ENDED AFTER 20 S, ITS LINK UP: NOT RENEWED, OR TAKEN BACK; SINCE IT BEGAN "
        data = row(1, start + "IN THE LAST MINUTE: " + counts + ", 6 VISITS PASSED OVER (120 MS IN 1 S), 3 MS CARD IPC, 4 MS INTERFACE")
        data += row(2, start + lease + counts) + row(3, start + lease.replace("LINK UP", "LINK DOWN") + counts)
        result = Timeline().add(data)
        sends = dict(taken=2, refused=1, unanswered=3, down=4)
        self.assertEqual(result["events"], [
            dict(ms=1000, event="card2-minute", skipped=6, **sends),
            dict(ms=2000, event="card2-lease-ended", seconds=20, link_up=True, **sends),
            dict(ms=3000, event="card2-lease-ended", seconds=20, link_up=False, **sends)])
        self.assertNotIn("192.0.", json.dumps(result))

    def test_untrusted_or_incomplete_lease_line(self):
        line = ("netstack(19) [NETSTACK] CARD 2 LEASE OF 192.0.2.88 ENDED AFTER 20 S, ITS LINK UP: "
                "NOT RENEWED, OR TAKEN BACK; SINCE IT BEGAN 2 FRAMES TAKEN, 1 REFUSED, 3 UNANSWERED, 4 WITH THE LINK DOWN")
        for bad in [line.replace("CARD 2", "CARD 0"), line.replace("netstack", "shell"), line[:-1],
                    line.replace("192.0.2.88", "private"), line + " private", line.replace("20 S", "9" * 40 + " S")]:
            self.assertEqual(Timeline().add(row(1, bad))["events"], [])

    def test_minute_is_distinct_from_acks(self):
        sample = row(1, "netstack(19) [NETSTACK] CARD 2 IN THE LAST MINUTE: 1 FRAMES TAKEN, 6 REFUSED OR UNANSWERED, 2 VISITS PASSED OVER (2000 MS IN 5 S)")
        sample += row(2, "wcn_wifi(13) [WCN_WIFI] W8: DATA NO ACK 8 OF 128")
        self.assertEqual(Timeline().add(sample)["events"], [
            dict(event="card2-minute", ms=1000, taken=1, refused_or_unanswered=6, skipped=2),
            dict(event="tx", ms=2000, unacked=8, completed=128)])

    def test_same_boot_and_bounded_reads(self):
        client, save, sleep = Mock(), Mock(), Mock()
        client.ready.return_value = BOOT
        client.ring.side_effect = [UP, UP + LOST]
        observe(client, 2, 60, save, sleep)
        self.assertEqual(client.ring.call_count, 2)
        self.assertEqual(client.ready.call_count, 4)
        sleep.assert_called_once_with(60)
        self.assertEqual(save.call_count, 2)
        self.assertEqual(save.call_args.args[0]["overlap"], 1)

    def test_changed_boot_does_not_publish(self):
        for ids in ([None], [BOOT, "mind-boot-8"], [BOOT, BOOT]):
            client, save = Mock(), Mock()
            client.ready.side_effect = ids
            client.ring.return_value = row(1, "effector(36) EFFECTOR: BOOT ID mind-boot-8 (NATIVE CONTRACT 1.6)")
            with self.assertRaises(ValueError):
                observe(client, 1, 60, save)
            save.assert_not_called()


if __name__ == "__main__":
    unittest.main()
