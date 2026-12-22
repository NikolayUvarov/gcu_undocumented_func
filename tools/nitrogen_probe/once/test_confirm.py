import unittest
import confirm


class RequestTest(unittest.TestCase):
    def setUp(self):
        self.now = 0
        self.states = ["armed", "waiting", "pads", "absent"]
        self.actions = []
        self.nonces = set()
        self.props = {"ro.product.device": "nitrogen", "ro.build.version.incremental": "V12.0.1.0.QEDMIXM",
                      "sys.boot_completed": "1", "ro.boot.flash.locked": "0"}

    def shell(self, *cmd):
        if cmd[0] == "getprop":
            return self.props[cmd[1]]
        self.assertEqual(cmd[:5], ("content", "call", "--uri", confirm.URI, "--method"))
        self.actions.append(cmd[5])
        self.nonces.add(cmd[7])
        self.assertRegex(cmd[7], r"^[a-f0-9]{32}$")
        return "Result: Bundle[{state=" + self.states.pop(0) + "}]"

    def step(self, delta):
        self.now += delta

    def run_once(self, **kw):
        return confirm.request(self.shell, "pads", clock=lambda: self.now, sleep=self.step, **kw)

    def test_one_time(self):
        self.assertTrue(self.run_once())
        self.assertEqual(self.actions, ["pads", "take", "take", "cancel"])
        self.assertEqual(len(self.nonces), 1)
        self.states = ["armed", "absent", "absent"]
        self.assertFalse(self.run_once())
        self.assertEqual(len(self.nonces), 2)

    def test_configuration(self):
        for key in self.props:
            old = self.props[key]
            self.props[key] = "other"
            with self.assertRaises(RuntimeError):
                self.run_once()
            self.props[key] = old
        self.assertFalse(self.actions)

    def test_kernel_request_is_distinct(self):
        for approved in ("pads", "preview", "absent", "milestone"):
            self.states = ["armed", approved, "absent"]
            self.assertEqual(confirm.request(self.shell, "milestone", clock=lambda: self.now,
                                             sleep=self.step), approved == "milestone")
            self.assertEqual(self.actions[-3:], ["milestone", "take", "cancel"])
        self.states = ["armed", "milestone", "absent"]
        self.assertFalse(self.run_once())

    def test_kernel_needs_unlocked_nitrogen(self):
        self.props["ro.boot.flash.locked"] = "1"
        with self.assertRaises(RuntimeError):
            confirm.request(self.shell, "milestone")
        self.assertFalse(self.actions)

    def test_no_approval(self):
        for state in ("preview", "absent", "cancelled", "other"):
            self.states = ["armed", state, "absent"]
            self.assertFalse(self.run_once())
        self.states = ["armed", "waiting", "cancelled"]
        self.assertFalse(self.run_once(wait=0.3))
        self.assertEqual(self.actions[-1], "cancel")

    def test_refusal_and_incomplete_reply(self):
        self.states = ["busy"]
        with self.assertRaises(RuntimeError):
            self.run_once()
        self.assertEqual(self.actions, ["pads"])
        self.states = ["armed", "pads}] trailing", "cancelled"]
        with self.assertRaises(RuntimeError):
            self.run_once()
        self.assertEqual(self.actions[-1], "cancel")


if __name__ == "__main__":
    unittest.main()
