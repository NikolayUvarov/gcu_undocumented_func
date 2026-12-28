# Confirm one Mi Max 3 RAM trial from Android

The APK presents the pending operation on a connected phone. The
trusted PC prepares the payload and controls USB. This is a lab tool
for [100005-MOB-0083](../../../issues/100005-MOB-0083-xiaomi-max-backup-boot.md).
Version 5 adds a distinct `init` confirmation for a RAM-only kernel
and its first EL0 task. No previous mode accepts that confirmation.
Use it only for a reviewed one-CPU package after matching the package
hash and the controls. Keep USB connected. After 100 s without a
return, use Power. A dead tick can prevent the trial reset.
The app also offers the interrupt return probe (`vector`) and distinguishes the read-only SDCC2 pad probe, the pre-interrupt
kernel test (`milestone`) and the separate timer test (`timer`). Each
operation requires its own foreground confirmation. An earlier APK cannot confirm a vector request. Never substitute
an approval for another mode. Before `--mode vector`, check the
reviewed package. Recover with Power after 100 s without a return.
Report a hang before considering any further trial.
Before `--mode timer`, match the verified timer package and the review
record. The timer checks have 18–60 s reset delays. Recover with Power
after 90 s without a return and report a hang before any further trial.

Build with a JDK, zip, Android platform 34 and Build Tools 34.0.0. Set
`ONCE_KEYSTORE` to the absolute path of a private lab keystore and
`ONCE_KEY_PASSWORD` to the matching key and store password. Keep both
outside the repository. Use a new output path for each build.

```sh
bash build.sh /tmp/nitrogen-once.apk
adb -s "$serial" install /tmp/nitrogen-once.apk
adb -s "$serial" shell am start -n os.mindcore.nitrogen.once/.Launcher
python3 -B confirm.py --serial "$serial" --mode preview
```

The preview only checks the round trip. Open the app first, review the
operation, tap the button and confirm in the dialog. The host must
receive the matching approval within 55 seconds. The phone discards an
unused request after 60 seconds or process exit. Dismissing the dialog
leaves the request unapproved. A disconnected PC cannot collect it.
A second PC process cannot reuse an old approval. ADB is trusted.
This is an interaction guard, not protection against a compromised PC.

On the bench, run `confirm.py --mode pads --serial "$serial"` immediately
before the existing host pad trial, with the same ADB tool and serial.
Only a zero exit from this specific invocation may start that trial.
Never chain preview to a device operation. Recheck product, USB identity,
unlocked state and the known [pad image hash](../../../docs/boards/xiaomi-mi-max3.md)
in the host runner. It uses a single FASTBOOT RAM download. No permanent
boot selection is stored. Windows may need elevation for the temporary
FASTBOOT share. The helper alone cannot reboot the phone.

For `--mode milestone` use the version 5 APK and the same serial.
The host checks the unlocked nitrogen build before arming. Approval
is specific to a single request and describes a RAM-only test with
a timed PSCI reset and possible need for manual recovery. It gives no
permission to install an image. Prepare and verify the pre-IRQ package
before asking for confirmation. The local runner must separately
verify the expected APK, kernel package, FASTBOOT identity and unlocked
state. There is no operation to accept an arbitrary path or a command
from the app. On expiration or any mismatch, leave Android running.

The app has no network, file or reboot permissions. Android reserves
[REBOOT](https://developer.android.com/reference/android/Manifest.permission#REBOOT)
for system use. The provider requires DUMP and checks the shell UID via
[Binder](https://developer.android.com/reference/android/os/Binder#getCallingUid()).
Check the host logic with `python3 -B test_confirm.py`. A preview on
an emulator does not establish compatibility with MIUI.

Before arming any RAM trial on the paired MIUI build, the host
checks the screen, keyguard and focused launcher window. MIUI can report
a resumed activity even while StatusBar owns the locked display. If the
window state is absent or ambiguous, open the app and retry. Preview
retains the emulator path. The host prints the confirmation prompt only
after the phone has accepted the new request. This check never unlocks
the phone or approves a request.
