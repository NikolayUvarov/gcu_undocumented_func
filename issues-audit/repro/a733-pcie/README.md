# A733 vendor-Ubuntu PCIe recovery (205-MOB-0023)

This is the exact workaround installed on the audited Orange Pi 4 Pro, Ubuntu
1.0.6, kernel `5.15.147-sun60iw2`, sunxi-pcie 1.2.3, Realtek `10ec:5765` SSD
`HYV128X3(XT)` / `VC400618`. It is not a MIND driver or an NVMe-root solution.
See the [audit](../../2026-12-09-orangepi4pro-a733-audit.md#follow-up-nvme-recovered-under-vendor-ubuntu-2026-12-09)
for the experiment, successful reboots and untested cases.

The overlay limits link speed from boot. If the driver still times out, the
post-SD-root service clears the pending speed request and toggles LTSSM once,
then rescans. It refuses a different board, kernel, controller, target speed or
host state. It does not change regulators, slot power, PERST# or PHY settings.
Root access to `/dev/mem` is required for these audited controller registers;
do not generalize the addresses or use it concurrently with another PCIe probe.

To reproduce on that configuration, compile the overlay with `dtc`, preview it
with `fdtoverlay` against the installed DTB, and check `max-link-speed = 1` before
installing it in `/boot/overlay-user/a733-pcie-gen1.dtbo`. Add only
`a733-pcie-gen1` to `user_overlays` in `/boot/orangepiEnv.txt`, keeping its other
settings. Install the Python file root-owned, mode 0755, at
`/usr/local/sbin/a733-pcie-recover.py`, and the unit root-owned, mode 0644, at
`/etc/systemd/system/a733-pcie-recover.service`. Run `systemctl daemon-reload`
and `systemctl enable a733-pcie-recover.service`. The Gen1 overlay must be active
after reboot before the service can act. No installer or card writer runs here.

Inspect with `journalctl -b -u a733-pcie-recover.service`, `lspci -vv`, `lsblk`
and `smartctl -a /dev/nvme0`. No partition or filesystem is created.

To revert, disable the unit, remove only this overlay name from `user_overlays`,
and reboot. A new kernel needs a fresh review; the script refuses it.
Cold power-on, Gen3, sustained writes and flush/recovery remain untested.
