import unittest

from log_identity import classify


SHA = "a" * 64
OTHER = "b" * 64


def block(name, body, written=None, state="closed"):
    n = len(body)
    return (f"=== MIND-LOG {name}: {written or n} bytes written, {n} kept, {state} ===\n".encode()
            + body + (b"" if body.endswith(b"\n") else b"\n"))


def saved(sha=SHA):
    return block("u-boot", b"U-Boot 2026.10\nkept at 40000 ms before MIND: volume sha256 "
                 + sha.encode() + b", reason at start 0, auto 1\n")


class Identity(unittest.TestCase):
    def test_loader_only_and_combined(self):
        for suffix in [b"", block("kernel", b"ok\n"), block("kernel", b"\xffno newline", 999,
                       "not closed (a crash, a hang or a cut)")]:
            self.assertEqual(classify(saved() + suffix, SHA), "volume-match")

    def test_stale_stamp_cannot_be_replaced_by_a_log_line(self):
        fake = block("kernel", b"volume sha256 " + SHA.encode() + b"\n" + saved())
        self.assertEqual(classify(saved(OTHER) + fake, SHA), "mismatch")
        self.assertEqual(classify(fake, SHA), "malformed")
        self.assertEqual(classify(saved() + saved(), SHA), "malformed")

    def test_truncated_or_unbound(self):
        for data in [saved()[:-1], saved() + b"x", saved() + block("kernel", b"example")[:-1],
                     saved().replace(b"closed", b"open"), saved("a" * 65)]:
            self.assertEqual(classify(data, SHA), "malformed")
        for sha in (None, "", "x"*64, 2):
            self.assertEqual(classify(saved(), sha), "unknown-volume")
        self.assertEqual(classify(b"", SHA), "missing")

    def test_repeated_volume_is_not_a_run_id(self):
        self.assertEqual(classify(saved(), SHA, saved()), "unchanged")
        self.assertEqual(classify(saved(), SHA, saved(OTHER)), "volume-match")


if __name__ == "__main__":
    unittest.main()
