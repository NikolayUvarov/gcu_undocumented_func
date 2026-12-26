import unittest
import confirm


class RequestTest(unittest.TestCase):
    def setUp(self):
        self.policy = "  showing=false\n      mIsShowing=false\n  screenState=SCREEN_STATE_ON"
        self.displays = "  mCurrentFocus=Window{94ac u0 os.mindcore.nitrogen.once/.Launcher}"
        self.now = 0
        self.states = ["armed", "waiting", "pads", "absent"]
        self.actions = []
        self.nonces = set()
        self.props = {"ro.product.device": "nitrogen", "ro.build.version.incremental": "V12.0.1.0.QEDMIXM",
                      "sys.boot_completed": "1", "ro.boot.flash.locked": "0"}

    def shell(self, *cmd):
        if cmd[0] == "getprop":
            return self.props[cmd[1]]
        if cmd == ("dumpsys", "window", "policy"):
            return self.policy
        if cmd == ("dumpsys", "window", "displays"):
            return self.displays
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

    def test_screen_must_be_on_and_unlocked_before_arming(self):
        for policy in ("", self.policy.replace("false", "true"), self.policy.replace("_ON", "_OFF"),
                       self.policy.replace("mIsShowing=false", "mIsShowing=true"), self.policy + "\n showing=false"):
            self.assertFalse(confirm.foreground(policy, self.displays))
        self.policy = self.policy.replace("showing=false", "showing=true")
        with self.assertRaises(confirm.NotForeground):
            self.run_once()
        self.assertEqual(self.actions, [])

    def test_foreground_is_the_exact_window(self):
        self.assertTrue(confirm.foreground(self.policy, self.displays.replace("/.", "/" + confirm.PACKAGE + ".")))
        for text in ("", "mCurrentFocus=Window{dfd6888 u0 StatusBar}", self.displays.replace("u0", "u10"),
                     self.displays.replace("once", "once2"), self.displays + "\n" + self.displays):
            self.assertFalse(confirm.foreground(self.policy, text))
        self.displays = "mCurrentFocus=null"
        with self.assertRaises(confirm.NotForeground):
            confirm.request(self.shell, "milestone")
        self.assertEqual(self.actions, [])

    def test_notify_only_after_arming(self):
        notifications = []
        def notify():
            notifications.append(tuple(self.actions))
        self.assertTrue(self.run_once(armed=notify))
        self.states = ["busy"]
        with self.assertRaises(RuntimeError):
            self.run_once(armed=notify)
        self.assertEqual(notifications, [("pads",)])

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

    def test_each_approval_is_specific_to_its_mode(self):
        for requested in confirm.MODES:
            for approved in confirm.MODES:
                self.states = ["armed", approved, "absent"]
                self.assertEqual(confirm.request(self.shell, requested, clock=lambda: self.now,
                                                 sleep=self.step), approved == requested)
                self.assertEqual(self.actions[-3:], [requested, "take", "cancel"])

    def test_init_does_not_arm_over_a_locked_display(self):
        self.policy = self.policy.replace("showing=false", "showing=true")
        with self.assertRaises(confirm.NotForeground):
            confirm.request(self.shell, "init")
        self.assertFalse(self.actions)

    def test_vector_requires_its_own_visible_window(self):
        self.displays = "mCurrentFocus=Window{94ac u0 com.android.settings/.Settings}"
        with self.assertRaises(confirm.NotForeground):
            confirm.request(self.shell, "vector")
        self.assertFalse(self.actions)

    def test_timer_requires_visible_unlocked_phone(self):
        self.policy = self.policy.replace("showing=false", "showing=true")
        with self.assertRaises(confirm.NotForeground):
            confirm.request(self.shell, "timer")
        self.assertFalse(self.actions)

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
