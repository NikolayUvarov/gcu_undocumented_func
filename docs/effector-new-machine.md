# A new gate machine: what to prepare, and how to hand it over

**Version:** 1.0 (2026-12-31) · Russian: [effector-new-machine_RU.md](effector-new-machine_RU.md) · **Owner:** the kernel track (`KRN`) · **Serves:** MC-12.1, MC-12.9

For whoever prepares a computer for the landing gate: a person, or an agent the maintainer has given it to. It leads to the state `x32-128` is in: a user `gater` without root, whose own service runs Effector's agent. The kernel session does the rest (section 7). How the machines are used is in [effector.md](effector.md).

**How far this is tried:** the setup script has prepared three machines with Ubuntu 24.04. The user, the service and the groups are those of `x32-128`, read there on 2026-12-31. The page as a whole has not been followed on a new machine yet, so report what does not fit.

**Rules for the one who prepares it:**
- The work needs root on that machine alone. Change nothing else on the network.
- No key, password or token goes into a report, an issue or a commit.
- Do not send builds or gates there. Do not add the machine to a pool.
- If a step fails, stop and report its output. Do not work around it with another version of a package.

## 1. The machine

| What | Needed | Why |
|---|---|---|
| Processor | x86-64, 8 threads or more; 16 or more is better | one QEMU group takes four threads, one group sixteen |
| Memory | 32 GB or more; 64 GB with 16 threads or more | builds of 170 programs beside the guests |
| Disk | an SSD or NVMe, 250 GB or more free on the system's own file system; 500 GB is better | one lane holds 45 GB: 22 in its clone, 21 to 26 in its temporary directory (x32-128, 2026-12-31) |
| Network | wired | runs of hours are started and followed over it |
| Kind | the system on the machine itself: no WSL2, no virtual machine | under WSL2 the guest's clock is not the host's (000-KRN-0296) |

**In the firmware (BIOS):**
- virtualization on (VT-x or AMD-V), so that `/dev/kvm` exists;
- clocks and power limits at the maker's values, no overclocking. An i9-13900K failed here on compilers under load (2026-10-26);
- after a power cut: on again by itself;
- boot from the network off.

## 2. The system

- **Ubuntu Server 24.04 LTS, x86-64.** It is the system of CI's runners, with QEMU 8.2.2, OVMF and AAVMF 2024.02, swtpm 0.7.3, Python 3.12 and g++ 13. Not 22.04: QEMU has to be built there. Not 26.04: its AppArmor profile stops `swtpm` in some directories (000-KRN-0439). Not the desktop edition: it sleeps, and its `systemd-oomd` may end a build.
- **One ext4 file system** for `/`, `/home`, `/tmp` and `/var/tmp`. `/tmp` stays on the disk, not in memory. **Mind the installer:** with LVM, Ubuntu Server gives `/` a part of the disk alone, 100 GB on a large one. Give it all of it, or extend it afterwards.
- **It must come up by itself after a restart,** with no password for a disk and nothing to mount by hand. `gater`'s home lies on the system disk.
- **A host name of its own.** It becomes part of the machine's name in Effector.

**Never asleep, never restarted by itself,** as root:

```bash
systemctl mask sleep.target suspend.target hibernate.target hybrid-sleep.target
timedatectl set-ntp true
printf 'Unattended-Upgrade::Automatic-Reboot "false";\n' > /etc/apt/apt.conf.d/52mind-no-reboot
mkdir -p /etc/needrestart/conf.d && echo "\$nrconf{restart} = 'l';" > /etc/needrestart/conf.d/50-mind.conf
```

The last line keeps an update from restarting the agent in the middle of a run.

## 3. The user `gater`

| Setting | Value |
|---|---|
| Name, shell | `gater`, `/bin/bash` |
| Home | `/home/gater`, a real directory on the system disk, mode 750 |
| Groups | its own and `kvm`. **Not** `sudo`, `adm`, `docker` or `libvirt` |
| Password | none (locked) |
| Lingering | on, so that its services run without a login |

```bash
useradd -m -s /bin/bash gater
chmod 750 /home/gater
usermod -aG kvm gater
loginctl enable-linger gater
```

## 4. Packages and Rust

```bash
apt-get update && apt-get install -y git ca-certificates
runuser -u gater -- git clone https://github.com/NikolayUvarov/gcu_undocumented_func /home/gater/setup-clone
NEEDRESTART_SUSPEND=1 /home/gater/setup-clone/scripts/setup_build_env.sh gater /home/gater/setup-clone
apt-get install -y --no-install-recommends g++-aarch64-linux-gnu ffmpeg rsync smartmontools stress-ng
apt-mark hold qemu-system-x86 qemu-system-arm qemu-utils ovmf qemu-efi-aarch64 swtpm swtpm-tools
```

- The script installs QEMU, the firmware, `swtpm`, Java, the Secure Boot tools and `openssh-server`, and for `gater` `rustup` with the toolchain the repository pins. It restarts nothing and may be run again. Its last line must be `>>> Ready: …`.
- **What the second-to-last command installs is not in the script.** The aarch64 build needs `aarch64-linux-gnu-g++`. Without `ffmpeg` the camera's checks leave out a part and still pass.
- **`apt-mark hold`** keeps an automatic update from changing QEMU or the firmware in the middle of a gate. They are what the evidence is tied to (MC-12.9), so they change only on purpose. The other packages go on getting their security updates.
- **No proxy** for `gater`. If one is needed, set `NO_PROXY=127.0.0.1,localhost,::1` as well: the tests serve on the machine itself.
- **Reachable over HTTPS:** `github.com`, `crates.io`, `index.crates.io`, `static.crates.io`, `static.rust-lang.org`, Ubuntu's archives and Effector's server.

## 5. Effector's agent

The maintainer gives the installer and its enrolment. It is set up **as `gater`, in user mode,** not as root:

| Setting | Value |
|---|---|
| Service | `~gater/.config/systemd/user/ConfigAgent.service`, enabled; `Restart=always` |
| Start | `agent -service --userspace`, from `~gater/.local/share/ConfigAgent` |
| Version | one that reports `renewable_execution_timeout: true` (1.2.0.112 or later) |
| `parallel_limit`, on the Agents page | 2 for 8 threads, 3 for 12, 4 for 16 or more |

Commands for that service, as root: `systemctl --user -M gater@ status ConfigAgent`.

Restart the machine once. The agent must be online again within a few minutes, with nobody logged in.

## 6. An hour of load, before it is handed over

Two machines failed only under load: an i9-13900K, and `dev-ubuntu26`, whose disk lost its power after 12 minutes. So, as root, with nothing else running:

```bash
D=$(lsblk -nslo NAME,TYPE "$(findmnt -no SOURCE /)" | awk '$2 == "disk" {print $1; exit}'); echo "disk: $D"
smartctl -a /dev/$D > /root/smart-before.txt
BEGUN=$(date '+%F %T')
head -c 4G /dev/urandom > /dev/shm/load.src
stress-ng --cpu 0 --vm 2 --vm-bytes 50% --verify --metrics-brief --timeout 60m & LOAD=$!
while kill -0 $LOAD 2>/dev/null; do
    cp /dev/shm/load.src /var/tmp/load.bin && sync /var/tmp/load.bin && echo 1 > /proc/sys/vm/drop_caches && cmp /dev/shm/load.src /var/tmp/load.bin || echo "DISK FAULT at $(date)"
    sleep 60
done
wait $LOAD; echo "stress-ng ended with $?"
rm -f /dev/shm/load.src /var/tmp/load.bin
smartctl -a /dev/$D > /root/smart-after.txt
diff /root/smart-before.txt /root/smart-after.txt
journalctl -k --since "$BEGUN" | grep -iE "mce|hardware error|ata[0-9]+.*(error|reset|down)|nvme.*(timeout|reset)|I/O error|segfault|thermal|throttl"
```

It writes about 200 GB in all. **Good:** no `DISK FAULT`, `stress-ng` ends with 0, the last command prints nothing but throttling at most, and no count of errors, of power-ons or of reallocated sectors rose. **Anything else** goes into the report as it is, and the machine is not handed over.

## 7. The report

Run this as `gater` and send its output, with the results of section 6, to the maintainer:

```bash
. /etc/os-release; echo "$PRETTY_NAME $(uname -r) $(hostname)"
lscpu | grep -E "Model name|^CPU\(s\)|Virtualization"; free -g | sed -n 2p; df -hT / /home /tmp
id; stat -c '%a %U %n' /home/gater; ls /var/lib/systemd/linger; sudo -n true 2>&1 | head -1
test -r /dev/kvm -a -w /dev/kvm && echo "kvm: yes" || echo "kvm: NO"
timedatectl show -p NTPSynchronized; systemctl is-enabled sleep.target suspend.target
qemu-system-x86_64 --version | head -1; swtpm --version | head -1; python3 --version; java -version 2>&1 | head -1
aarch64-linux-gnu-g++ --version | head -1; ffmpeg -version | head -1; ls /usr/share/ovmf/OVMF.fd /usr/share/AAVMF/AAVMF_CODE.fd
. ~/.cargo/env; cd ~/setup-clone && rustup show active-toolchain
systemctl --user is-active ConfigAgent; systemctl --user is-enabled ConfigAgent
```

And in words: the machine's ID in Effector, `parallel_limit`, who else uses the machine, and whether it may be used day and night.

**Then the kernel session** measures a build and a group on it, adds its lanes to the gate, writes it into [effector.md](effector.md) and tells the tracks. Until that is done, no track sends anything there.
