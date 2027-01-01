#!/usr/bin/env python3
"""End-to-end QEMU acceptance suite for `264-LBD-0003` (Ladybird Milestones 5.3 & 5.4 on `x86_64` and `aarch64`):

1. Stream-installs the signed `MIND-APP-MANIFEST 3` `ladybird` `.zip` package (`ladybird.elf` +
   `helper imagedecoder.elf`, `helper requestserver.elf`, `helper webcontent.elf`) onto `apps:` (`MIND APPS`
   FAT32 volume) through `effector_gw`.
2. Configures `browse ladybird/requestserver public tcp 80,443 ...` via `netpolicy`, verifies plain-HTTP
   default refusal and private-address refusal (`MC-11.6`).
3. Launches `wm` and runs `apps:ladybird/ladybird.elf https://ladybird.mind.test/ --probe-isolation &` inside `wm`:
   - Follows `302 Found` redirect (`/` -> `/index.html`), decodes chunked + gzip HTML over TLS 1.3 (`tlsroots.pem`),
     loads external `/style.css`, `/app.js` (DOM JS), and `/logo.png` (decoded in isolated `imagedecoder.elf`).
   - Verifies least-authority isolation (`MC-3.1`, `MC-3.4`, `MC-3.8`, `MC-11.6`):
     * `ladybird.elf` (`Hub`) cannot use `ladybird/requestserver`'s grant (`HUB_NET_DENIED=true HUB_TLS_DENIED=true`),
       and drops `SLOT_NETWORK`/`SLOT_TLS` after lending them solely to `requestserver.elf`;
     * `webcontent.elf` and `imagedecoder.elf` hold ZERO network, TLS, or filesystem capabilities
       (`WC_NET_DENIED=true WC_FS_DENIED=true WC_CAPS=0x0`, `IMG_NET_DENIED=true IMG_CAPS=0x0`);
     * `UdpOpen`, `UdpSend`, loopback, and private-IP TCP inside `requestserver.elf` are refused (`Denied`).
4. Reads back the `wm` framebuffer via QEMU `screendump`, verifies chrome toolbar, CSS crimson banner (`#D4382C`),
   decoded emerald-green PNG (`#14B85A`), and royal-blue `<a id="next">` link (`#1D5CE0`), clicks the link inside
   `wm` via VirtIO tablet, verifies navigation to `/next.html` and screen re-paint to forest-green (`#167A3E`),
   then clicks Ladybird's Back (`<`) button in `wm` and verifies navigation & re-paint back to Page 1!
5. Cleanly closes `wm` + helpers (verifying zero user faults), stream-uninstalls `ladybird` via `effector_gw`
   (`deinstall`), and verifies `apps:ladybird/` is completely removed.
"""
import argparse
import gzip
import hashlib
import http.server
import os
import re
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
sys.path.insert(0, str(ROOT / "scripts"))

import app_package  # noqa: E402
import effector_server  # noqa: E402
import fat32  # noqa: E402
import qemu_smoke  # noqa: E402
import sign_manifest  # noqa: E402


def make_solid_png(width: int, height: int, r: int, g: int, b: int) -> bytes:
    def chunk(tag: bytes, payload: bytes) -> bytes:
        crc = zlib.crc32(tag + payload) & 0xFFFFFFFF
        return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    row = b"\x00" + bytes([r, g, b]) * width
    idat = zlib.compress(row * height, level=6)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def parse_ppm(data: bytes):
    idx = 0
    tokens = []
    while len(tokens) < 4:
        while idx < len(data) and data[idx] in b" \t\r\n":
            idx += 1
        if idx < len(data) and data[idx] == ord("#"):
            while idx < len(data) and data[idx] != ord("\n"):
                idx += 1
            continue
        start = idx
        while idx < len(data) and data[idx] not in b" \t\r\n":
            idx += 1
        tokens.append(data[start:idx].decode("ascii"))
    assert tokens[0] == "P6" and int(tokens[3]) == 255, tokens
    # Skip single whitespace delimiter before binary raster.
    idx += 1
    w, h = int(tokens[1]), int(tokens[2])
    raster = memoryview(data)[idx:idx + w * h * 3]
    assert len(raster) == w * h * 3, (len(raster), w, h)
    return w, h, raster


def count_color_in_rect(raster, scr_w, scr_h, rect, target_rgb, tol=14):
    rx, ry, rw, rh = rect
    tr, tg, tb = target_rgb
    x0, y0 = max(0, rx), max(0, ry)
    x1, y1 = min(scr_w, rx + rw), min(scr_h, ry + rh)
    hits = []
    for y in range(y0, y1):
        row_off = y * scr_w * 3
        for x in range(x0, x1):
            o = row_off + x * 3
            if (
                abs(raster[o] - tr) <= tol
                and abs(raster[o + 1] - tg) <= tol
                and abs(raster[o + 2] - tb) <= tol
            ):
                hits.append((x, y))
    return hits


def generate_tls13_certs(cert_dir: Path):
    def run_openssl(*cmd):
        subprocess.run(["openssl", *cmd], cwd=cert_dir, check=True, capture_output=True)

    (cert_dir / "ext.cnf").write_text(
        "subjectAltName=DNS:ladybird.mind.test,DNS:mind.test,IP:11.0.2.80\n"
        "extendedKeyUsage=serverAuth\n"
        "basicConstraints=critical,CA:FALSE\n"
    )
    run_openssl(
        "req", "-x509", "-newkey", "rsa:2048", "-nodes",
        "-keyout", "ca.key", "-out", "ca.pem", "-days", "2",
        "-subj", "/CN=MIND Ladybird Test CA",
        "-addext", "basicConstraints=critical,CA:TRUE",
        "-addext", "keyUsage=critical,keyCertSign",
    )
    run_openssl(
        "req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes",
        "-keyout", "server.key", "-out", "server.csr",
        "-subj", "/CN=ladybird.mind.test",
    )
    run_openssl(
        "x509", "-req", "-in", "server.csr",
        "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial",
        "-out", "server.pem", "-days", "2", "-extfile", "ext.cnf",
    )


def start_test_web_servers(cert_dir: Path):
    logo_png = make_solid_png(40, 40, 20, 184, 90)  # #14B85A emerald green
    index_html = (
        "<!doctype html><html><head><meta charset=\"utf-8\">"
        "<title>Initial Title</title>"
        "<link rel=\"stylesheet\" href=\"/style.css\">"
        "</head><body>"
        "<h1 class=\"banner\">Ladybird HTTPS</h1>"
        "<p id=\"msg\">Static fallback text</p>"
        "<div style=\"margin:6px 0;\">"
        "<img id=\"badge\" src=\"/logo.png\" width=\"40\" height=\"40\" alt=\"badge\" "
        "style=\"vertical-align:middle;margin-right:12px;\">"
        "<a id=\"next\" href=\"/next.html\" "
        "style=\"display:inline-block;vertical-align:middle;width:180px;height:28px;line-height:28px;"
        "background:#1d5ce0;color:#ffffff;text-decoration:none;padding:2px 10px;font-weight:bold;\">"
        "Open Page Two</a>"
        "</div>"
        "<script src=\"/app.js\"></script>"
        "</body></html>"
    ).encode("utf-8")

    style_css = (
        "body { margin: 0; padding: 8px; background-color: #eef4ff; color: #162033; font-family: sans-serif; font-size: 13px; }\n"
        "h1, .banner { background-color: #d4382c; color: #ffffff; padding: 6px 10px; margin: 0 0 6px 0; font-size: 16px; }\n"
        "p { margin: 0 0 6px 0; }\n"
    ).encode("utf-8")

    app_js = (
        "document.title = \"Ladybird TLS13 Ready\";\n"
        "var el = document.getElementById(\"msg\");\n"
        "if (el) { el.textContent = \"DOM JS Executed on MIND Core\"; }\n"
    ).encode("utf-8")

    next_html = (
        "<!doctype html><html><head><meta charset=\"utf-8\">"
        "<title>Page Two Reached</title>"
        "<style>"
        "body { margin: 0; padding: 8px; background-color: #f2fff5; color: #162033; font-family: sans-serif; font-size: 13px; }"
        "h1, .banner { background-color: #167a3e; color: #ffffff; padding: 6px 10px; margin: 0 0 6px 0; font-size: 16px; }"
        "p { margin: 0 0 6px 0; }"
        "</style></head><body>"
        "<h1 class=\"banner\">Second Page Loaded</h1>"
        "<p id=\"msg\">Navigated via wm click</p>"
        "</body></html>"
    ).encode("utf-8")

    hits = []

    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt, *args):
            pass

        def do_GET(self):
            hits.append(self.path)
            if self.path == "/":
                self.send_response(302)
                self.send_header("Location", "/index.html")
                self.send_header("Content-Length", "0")
                self.send_header("Connection", "close")
                self.end_headers()
                return

            if self.path == "/index.html":
                gz = gzip.compress(index_html)
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Encoding", "gzip")
                self.send_header("Transfer-Encoding", "chunked")
                self.send_header("Connection", "close")
                self.end_headers()
                # Send in 2 HTTP/1.1 chunks to exercise chunked + gzip decoding together.
                mid = max(1, len(gz) // 2)
                for part in (gz[:mid], gz[mid:]):
                    if part:
                        self.wfile.write(f"{len(part):x}\r\n".encode("ascii") + part + b"\r\n")
                self.wfile.write(b"0\r\n\r\n")
                self.wfile.flush()
                return

            routes = {
                "/style.css": ("text/css; charset=utf-8", style_css),
                "/app.js": ("application/javascript; charset=utf-8", app_js),
                "/logo.png": ("image/png", logo_png),
                "/next.html": ("text/html; charset=utf-8", next_html),
            }
            if self.path in routes:
                ctype, payload = routes[self.path]
                self.send_response(200)
                self.send_header("Content-Type", ctype)
                self.send_header("Content-Length", str(len(payload)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(payload)
                self.wfile.flush()
                return

            self.send_response(404)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Length", "9")
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(b"Not Found")

    https_httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.maximum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(certfile=str(cert_dir / "server.pem"), keyfile=str(cert_dir / "server.key"))
    https_httpd.socket = ctx.wrap_socket(https_httpd.socket, server_side=True)

    http_httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)

    threading.Thread(target=https_httpd.serve_forever, daemon=True).start()
    threading.Thread(target=http_httpd.serve_forever, daemon=True).start()
    return https_httpd, http_httpd, hits


def start_dns_responder():
    dns = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    dns.bind(("127.0.0.1", 0))
    dns_port = dns.getsockname()[1]

    def serve():
        while True:
            try:
                data, peer = dns.recvfrom(512)
            except OSError:
                return
            end = 12
            while end < len(data) and data[end] != 0:
                end += data[end] + 1
            end += 5
            qname = data[12:end - 5].lower()
            if qname == b"\x08ladybird\x04mind\x04test":
                ip_bytes = bytes([11, 0, 2, 80])
            elif qname == b"\x04priv\x04mind\x04test":
                ip_bytes = bytes([10, 0, 2, 2])
            else:
                ip_bytes = None
            ans = (
                data[:2]
                + bytes([0x81, 0x80 if ip_bytes else 0x83])
                + data[4:6]
                + (b"\x00\x01" if ip_bytes else b"\x00\x00")
                + b"\x00" * 4
                + data[12:end]
            )
            if ip_bytes:
                ans += b"\xc0\x0c\x00\x01\x00\x01\x00\x00\x00\x3c\x00\x04" + ip_bytes
            dns.sendto(ans, peer)

    threading.Thread(target=serve, daemon=True).start()
    return dns, dns_port


def run_suite(args) -> None:
    arch = args.arch
    beat_arch = "arm64" if arch == "aarch64" else "x64"
    image_dir = ROOT / ("aarch64_root" if arch == "aarch64" else "usb_root")
    boot_efi = "EFI/BOOT/BOOTAA64.EFI" if arch == "aarch64" else "EFI/BOOT/BOOTX64.EFI"
    assert (image_dir / boot_efi).is_file(), f"missing built OS image at {image_dir / boot_efi}"

    if args.package_zip:
        pkg_zip = Path(args.package_zip)
    else:
        lbd_out = ROOT / f"ports/target/ladybird/{arch}"
        pkg_zip = lbd_out / f"ladybird-1-{arch}.zip"
        m_abi = re.search(r"^\s*pub const ABI_VERSION:\s*u32\s*=\s*(\d+)\s*;", (ROOT / "common/abi.rs").read_text(), re.M)
        repo_abi = m_abi.group(1) if m_abi else ""
        stamped_pkg = (lbd_out / ".pkg_abi_version").read_text().strip() if (lbd_out / ".pkg_abi_version").is_file() else ""
        if not pkg_zip.is_file() or stamped_pkg != repo_abi:
            subprocess.run([str(ROOT / "ports/ladybird/package/build_package.sh"), "--require-engine", arch], check=True)
    assert pkg_zip.is_file(), f"missing signed Ladybird package zip at {pkg_zip} (run ports/ladybird/package/build_package.sh {arch})"
    archive_bytes = pkg_zip.read_bytes()
    archive_sha = hashlib.sha256(archive_bytes).hexdigest()

    qemu_smoke.IMAGE = image_dir.name
    qemu_smoke.BOOT_EFI = boot_efi

    public = sign_manifest.public_key(app_package.TEST_SEED)
    agent_id, token = f"mind-lbd-{arch}", "mind-effector-ladybird-token"
    eff_server = effector_server.EffectorFixture(token=token).start()
    subprocess.run(
        [
            "openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
            "-nodes", "-days", "1", "-subj", "/CN=localhost",
            "-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1,IP:10.0.2.2,IP:11.0.2.2",
            "-addext", "basicConstraints=critical,CA:FALSE",
            "-addext", "extendedKeyUsage=serverAuth",
            "-keyout", str(eff_server.key), "-out", str(eff_server.certificate),
        ],
        check=True,
        capture_output=True,
    )
    eff_server.leaf_pin = hashlib.sha256(ssl.PEM_cert_to_DER_cert(eff_server.certificate.read_text())).hexdigest()
    eff_server.server.tls_context.load_cert_chain(eff_server.certificate, eff_server.key)
    dns_sock, dns_port = start_dns_responder()

    with tempfile.TemporaryDirectory(prefix=f"smoke-lbd3-{arch}-", dir=image_dir) as boot_temp, \
         tempfile.TemporaryDirectory(prefix=f"lbd3-work-{arch}-") as work_temp:
        disk = Path(boot_temp)
        work = Path(work_temp)

        generate_tls13_certs(work)
        https_srv, http_srv, web_hits = start_test_web_servers(work)
        https_port = https_srv.server_address[1]
        http_port = http_srv.server_address[1]

        (disk / "EFI/BOOT").mkdir(parents=True)
        for name in [*(p.name for p in image_dir.glob("*.elf")), boot_efi]:
            shutil.copyfile(image_dir / name, disk / name)
        if (image_dir / "voice").is_dir():
            shutil.copytree(image_dir / "voice", disk / "voice")

        base_roots = (ROOT / "third_party/roots/cacert.pem").read_bytes()
        (disk / "tlsroots.pem").write_bytes(base_roots + b"\n" + (work / "ca.pem").read_bytes())
        sign_manifest.sign_volume(disk)

        apps_img = work / "apps-disk.img"
        extra_space = max(256 << 20, len(archive_bytes) * 5 + (64 << 20))
        fat32.build(apps_img, {}, label="MIND APPS", extra=extra_space)

        # Initial policy: Effector + DNS resolver; we add `browse ladybird/requestserver` via `netpolicy add`!
        (disk / "netpolicy.txt").write_text(
            f"resolver 11.0.2.2:{dns_port}\n"
            f"effector 11.0.2.2 tcp {eff_server.port} 86400 1000000000\n"
        )
        (disk / "data" / "effector").mkdir(parents=True, exist_ok=True)
        (disk / "data" / "mode.conf").write_text("development\n")
        (disk / "data" / "effector" / "effector.conf").write_text(
            f"effector-config 1\nserver https://11.0.2.2:{eff_server.port}/effector\n"
            f"pin leaf:{eff_server.leaf_pin}\nhostname mind-lbd-{arch}\n"
        )
        (disk / "data" / "effector" / "token").write_text(token + "\n")
        (disk / "data" / "effector" / "agent_id").write_text(agent_id + "\n")
        max_pkg_bytes = max(268435456, len(archive_bytes) + (32 << 20))
        (disk / "data" / "effector" / "policy").write_text(
            f"effector-policy 1\nagent on\nmax-bytes {max_pkg_bytes}\npackages on\n"
            f"package-key ladybird {public.hex()}\n"
        )

        fwd_script = work / "tcp_fwd.py"
        fwd_script.write_text(
            "import os, select, socket, sys\n"
            "s = socket.create_connection((sys.argv[1], int(sys.argv[2])))\n"
            "s.setblocking(False)\n"
            "os.set_blocking(0, False)\n"
            "fds = [0, s]\n"
            "while fds:\n"
            "    r, _, _ = select.select(fds, [], [], 30.0)\n"
            "    if not r: break\n"
            "    if 0 in r:\n"
            "        d = os.read(0, 65536)\n"
            "        if not d:\n"
            "            try: s.shutdown(socket.SHUT_WR)\n"
            "            except OSError: pass\n"
            "            fds.remove(0)\n"
            "        else: s.sendall(d)\n"
            "    if s in r:\n"
            "        try: d = s.recv(65536)\n"
            "        except BlockingIOError: continue\n"
            "        if not d: break\n"
            "        os.write(1, d)\n"
        )
        py_exe = sys.executable
        netdev = (
            f"user,id=n0,net=11.0.2.0/24,"
            f"guestfwd=tcp:11.0.2.80:443-cmd:{py_exe} {fwd_script} 127.0.0.1 {https_port},"
            f"guestfwd=tcp:11.0.2.80:80-cmd:{py_exe} {fwd_script} 127.0.0.1 {http_port}"
        )
        entropy_cpu = "max" if arch == "aarch64" else "qemu64,+rdrand"
        vm_args = argparse.Namespace(
            arch=arch,
            qemu=args.qemu or ("qemu-system-aarch64" if arch == "aarch64" else "qemu-system-x86_64"),
            cpus=args.cpus,
            memory=args.memory,
            firmware=args.firmware,
            aavmf_code=args.aavmf_code,
            aavmf_vars=args.aavmf_vars,
            disk="default",
            machine=None,
            cpu_model=None,
            uboot=None,
            headless=False,
        )

        vm = qemu_smoke.VM(
            vm_args,
            disk.relative_to(ROOT).as_posix(),
            tablet=(arch == "x86_64"),
            extra=[
                "-nic", "none", "-netdev", netdev, "-device", "virtio-net-pci,netdev=n0",
                "-drive", f"if=none,id=apps,format=raw,file={apps_img}", "-device", "virtio-blk-pci,drive=apps",
                "-cpu", entropy_cpu,
            ],
        )

        def eff_logs():
            return vm.command("dmesg -s effector", raw=True)

        def until_effector(target, seconds=240):
            deadline = time.monotonic() + seconds
            while time.monotonic() < deadline:
                out = eff_logs()
                if target in out:
                    return out
                time.sleep(1.0)
            raise AssertionError((target, eff_logs()[-3000:], vm.command("dmesg -s effector_gw", raw=True)[-2000:]))

        try:
            qemu_smoke.require(vm.service_logs("netstack", "[NETSTACK] DHCP"), "[NETSTACK] DHCP 11.0.2.15/24")
            until_effector("EFFECTOR: CONNECTED TO 11.0.2.2 (PINNED)", 90)
            qemu_smoke.require(vm.command("dmesg -s effector_gw", raw=True), "[EFFECTOR_GW] PACKAGES ON apps:")

            # 1. Stream-install signed MIND-APP-MANIFEST 3 `ladybird` package onto `apps:` via `effector_gw`.
            eff_server.publish(archive_bytes, package_id="ladybird-1.zip", bundle=True)
            cmd_install = eff_server.queue(
                agent_id,
                "deploy",
                f"mind-package-1:install:ladybird-1.zip:{len(archive_bytes)}:{archive_sha}",
            )
            out_ins = until_effector(f"EFFECTOR: DEPLOY {cmd_install} install ladybird-1.zip: ", 480)
            ins_line = re.search(rf"EFFECTOR: DEPLOY {cmd_install} install ladybird-1\.zip: ([^\r\n]*)", out_ins)[1]
            assert ins_line.startswith(f"installed ladybird 1 {arch} "), (ins_line, vm.command("dmesg -s effector_gw", raw=True)[-2000:])
            until_effector(f"EFFECTOR: ACK {cmd_install} ", 60)

            pkg_listing = vm.command("ls apps:ladybird/1", raw=True)
            for expected_file in ("ladybird.elf", "requestserver.elf", "webcontent.elf", "imagedecoder.elf", "MANIFEST", "MANIFEST.SIG"):
                assert expected_file in pkg_listing, (expected_file, pkg_listing)

            # 2. Configure `browse ladybird/requestserver public tcp 80,443 3600 50000000` in `netpolicy`.
            vm.send("netpolicy add browse ladybird/requestserver public tcp 80,443 3600 50000000\n")
            qemu_smoke.require(vm.expect("(Y/N)", timeout=30), 'ADD THE NETWORK POLICY LINE "browse ladybird/requestserver public tcp 80,443 3600 50000000"?')
            vm.send_bytes(b"y")
            out_pol = vm.expect("MIND> ", timeout=30)
            qemu_smoke.require(out_pol, "NETPOLICY: ADDED 1 LINE(S)")

            # Verify `requestserver.elf` standalone checks: plain HTTP refused by default, private resolved host refused (`MC-11.6`).
            out_http_refused = vm.command("run apps:ladybird/requestserver.elf http://ladybird.mind.test/index.html", raw=True, timeout=30)
            qemu_smoke.require(out_http_refused, "plain HTTP refused")
            out_priv_refused = vm.command("run apps:ladybird/requestserver.elf https://priv.mind.test/", raw=True, timeout=30)
            assert "STATUS=-" in out_priv_refused and "UDP_DENIED=true PRIV_DENIED=true" in out_priv_refused, out_priv_refused

            # 3. Start `wm` and launch `apps:ladybird/ladybird.elf` inside `wm`!
            # Note: `vm.command(..., raw=False)` uses `qemu_smoke`'s ordinal PID mapping consistently across
            # `STARTED PID=`, `vm.program_logs`, `stat`, `fg`, `kill`, and `[WM] WINDOW ... PID`.
            wm_started = re.search(r"STARTED PID=(\d+)", vm.command("run wm &"))
            assert wm_started, vm.command("dmesg -s loader", raw=True)[-1500:]
            wm_pid = int(wm_started[1])
            time.sleep(1.0)

            lbd_started = re.search(
                r"STARTED PID=(\d+)",
                vm.command("run apps:ladybird/ladybird.elf https://ladybird.mind.test/ --probe-isolation &"),
            )
            assert lbd_started, vm.command("dmesg -s loader", raw=True)[-2000:]
            lbd_pid = int(lbd_started[1])

            # Wait for helper spawn, isolation probe, and TLS 1.3 page load!
            lbd_logs = vm.program_logs(lbd_pid, "[LADYBIRD] LOADED STATUS=200", tries=240)
            if "[LADYBIRD] LOADED STATUS=200" not in lbd_logs:
                diag_tasks = vm.command("stat tasks", raw=True)
                diag_faults = vm.command("faults", raw=True)
                diag_dmesg = vm.command("dmesg", raw=True)[-3000:]
                raise AssertionError(
                    f"Ladybird did not reach LOADED STATUS=200.\n"
                    f"--- lbd_logs ---\n{lbd_logs}\n"
                    f"--- stat tasks ---\n{diag_tasks}\n"
                    f"--- faults ---\n{diag_faults}\n"
                    f"--- dmesg ---\n{diag_dmesg}"
                )

            # Look up real kernel PIDs of `requestserver`, `webcontent`, `imagedecoder` from `stat tasks`!
            tasks_table = vm.command("stat tasks", raw=True)
            real_pids = {
                name: int(rpid)
                for rpid, name in re.findall(r"^(\d+) PARENT=\d+ (\S+) ", tasks_table, re.M)
            }
            req_real_pid = real_pids["requestserver"]
            wc_real_pid = real_pids["webcontent"]
            img_real_pid = real_pids["imagedecoder"]

            # Verify least-authority isolation (`MC-3.1`, `MC-3.4`, `MC-3.8`, `MC-11.6`)!
            qemu_smoke.require(
                lbd_logs,
                "[LADYBIRD] ISOLATION HUB_NET_DENIED=true HUB_TLS_DENIED=true REQ_UDP_DENIED=true REQ_PRIV_DENIED=true REQ_CAPS=0x3 WC_NET_DENIED=true WC_FS_DENIED=true WC_CAPS=0x0 IMG_NET_DENIED=true IMG_CAPS=0x0",
            )
            qemu_smoke.require(lbd_logs, 'URL=https://ladybird.mind.test/index.html TITLE="Ladybird TLS13 Ready"')
            assert "TLS_SUITE=0000" not in lbd_logs, lbd_logs

            # Verify exact kernel capability tables via `caps <real_pid>` and `stat <real_pid>` (`MC-3.1`, `MC-3.4`)!
            wc_caps = vm.command(f"caps {wc_real_pid}", raw=True)
            img_caps = vm.command(f"caps {img_real_pid}", raw=True)
            req_caps = vm.command(f"caps {req_real_pid}", raw=True)
            wc_eps = sorted(int(s) for s in re.findall(r"^SLOT=(\d+) GEN=\d+ endpoint ", wc_caps, re.M))
            img_eps = sorted(int(s) for s in re.findall(r"^SLOT=(\d+) GEN=\d+ endpoint ", img_caps, re.M))
            req_eps = sorted(int(s) for s in re.findall(r"^SLOT=(\d+) GEN=\d+ endpoint ", req_caps, re.M))
            assert wc_eps == [43, 44], (wc_eps, wc_caps)
            assert img_eps == [43], (img_eps, img_caps)
            assert req_eps == [18, 20, 43], (req_eps, req_caps)
            assert not re.search(r"^SLOT=\d+ GEN=\d+ (?!endpoint|memory)", wc_caps, re.M), wc_caps
            img_stat = vm.command(f"stat {img_real_pid}", raw=True)
            req_stat = vm.command(f"stat {req_real_pid}", raw=True)
            qemu_smoke.require(img_stat, "CAPS=2/4095")
            qemu_smoke.require(req_stat, "CAPS=4/4095")

            # Verify `/`, `/index.html`, `/style.css`, `/app.js`, and `/logo.png` were fetched over TLS 1.3 through `RequestServer`.
            for expected_path in ("/", "/index.html", "/style.css", "/app.js", "/logo.png"):
                assert expected_path in web_hits, (expected_path, web_hits)

            # Read `wm`'s program log for Ladybird's PIXELS window geometry before bringing `wm` to foreground!
            wm_logs = vm.program_logs(wm_pid, "[WM] WINDOW", tries=40)
            wm_win_re = re.compile(
                rf'\[WM\] WINDOW (\d+) PID {lbd_pid} PIXELS (\d+)X(\d+) "[^"]*" AT (\d+),(\d+) (\d+)X(\d+)'
            )
            matches = list(wm_win_re.finditer(wm_logs))
            assert matches, f"wm did not log PIXELS window for PID {lbd_pid}: {wm_logs!r}"
            m_win = matches[-1]
            win_id, surf_w, surf_h, cx, cy, cw, ch = map(int, m_win.groups())
            # `wm` frame has a 1-cell border (`8x16` pixels at 1x scale).
            content_rect = ((cx + 1) * 8, (cy + 1) * 16, max(64, (cw - 2) * 8), max(64, (ch - 2) * 16))

            # Put `wm` in foreground so `wm` composites the desktop onto the GOP framebuffer!
            vm.send(f"fg {wm_pid}\n")
            vm.expect(f"FOREGROUND PID={wm_pid}", timeout=15)
            time.sleep(0.8)

            # 4. Read back `wm` framebuffer via QEMU `screendump` and verify rendered pixels!
            shot1 = vm.screenshot(still=True)
            vm.keep(f"ladybird-wm-page1-{arch}", shot1)
            scr_w, scr_h, raster1 = parse_ppm(shot1)

            toolbar_hits = count_color_in_rect(raster1, scr_w, scr_h, content_rect, (0x1E, 0x24, 0x30))
            tls_badge_hits = count_color_in_rect(raster1, scr_w, scr_h, content_rect, (0x18, 0x63, 0x3B))
            crimson_hits = count_color_in_rect(raster1, scr_w, scr_h, content_rect, (0xD4, 0x38, 0x2C))
            png_green_hits = count_color_in_rect(raster1, scr_w, scr_h, content_rect, (20, 184, 90))
            link_blue_hits = count_color_in_rect(raster1, scr_w, scr_h, content_rect, (0x1D, 0x5C, 0xE0))

            assert len(toolbar_hits) > 200, f"chrome toolbar not visible in wm screendump: {len(toolbar_hits)}"
            assert len(tls_badge_hits) > 50, f"TLS security badge not visible in wm screendump: {len(tls_badge_hits)}"
            assert len(crimson_hits) > 400, f"CSS #D4382C banner not visible in wm screendump: {len(crimson_hits)}"
            assert len(png_green_hits) > 200, f"decoded PNG #14B85A not visible in wm screendump: {len(png_green_hits)}"
            assert len(link_blue_hits) > 100, f"clickable link #1D5CE0 not visible in wm screendump: {len(link_blue_hits)}"

            # Compute exact screen click coordinate from the rendered `<a id="next">` pixels in `wm`!
            click_x = sum(p[0] for p in link_blue_hits) // len(link_blue_hits)
            click_y = sum(p[1] for p in link_blue_hits) // len(link_blue_hits)

            # Click the `<a href="/next.html">` link inside `wm` via VirtIO tablet!
            vm.tablet_at(click_x, click_y, width=scr_w, height=scr_h)
            time.sleep(0.15)
            vm.tablet_click("left", wait=0.12)

            # Wait for `/next.html` fetch and re-paint!
            deadline = time.monotonic() + 25
            while time.monotonic() < deadline and "/next.html" not in web_hits:
                time.sleep(0.2)
            assert "/next.html" in web_hits, f"click at ({click_x},{click_y}) did not navigate to /next.html: {web_hits}"
            time.sleep(0.8)

            shot2 = vm.screenshot(still=True)
            vm.keep(f"ladybird-wm-page2-{arch}", shot2)
            _, _, raster2 = parse_ppm(shot2)
            forest_green_hits = count_color_in_rect(raster2, scr_w, scr_h, content_rect, (0x16, 0x7A, 0x3E))
            assert len(forest_green_hits) > 400, (
                f"Page 2 #167A3E banner not visible after link click in wm: {len(forest_green_hits)}"
            )

            # Click Ladybird's Back (`<`) toolbar button using the exact rendered toolbar origin inside `wm`!
            tb_x0 = min(p[0] for p in toolbar_hits)
            tb_y0 = min(p[1] for p in toolbar_hits)
            back_x = tb_x0 + 22
            back_y = tb_y0 + 20
            vm.tablet_at(back_x, back_y, width=scr_w, height=scr_h)
            time.sleep(0.15)
            vm.tablet_click("left", wait=0.12)

            crimson_back_hits = []
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline:
                time.sleep(0.45)
                shot3 = vm.screenshot(still=False)
                _, _, raster3 = parse_ppm(shot3)
                crimson_back_hits = count_color_in_rect(raster3, scr_w, scr_h, content_rect, (0xD4, 0x38, 0x2C))
                if len(crimson_back_hits) > 400:
                    break
            assert len(crimson_back_hits) > 400, (
                f"Back button click at ({back_x},{back_y}) in wm did not re-paint Page 1 #D4382C banner: {len(crimson_back_hits)}"
            )

            # Return to shell (`Ctrl+Z` backgrounds `wm`), verify logs & zero faults, then stop `ladybird` & `wm`!
            vm.background(wm_pid)
            lbd_after = vm.command(f"logs {lbd_pid}")
            qemu_smoke.require(lbd_after, "-> URL=https://ladybird.mind.test/next.html")
            qemu_smoke.require(lbd_after, 'URL=https://ladybird.mind.test/next.html TITLE="Page Two Reached"')

            qemu_smoke.require(vm.command(f"kill {lbd_pid}"), f"KILLED PID={lbd_pid}")
            qemu_smoke.require(vm.command(f"kill {wm_pid}"), f"KILLED PID={wm_pid}")
            time.sleep(0.6)

            # Verify automatic charged-helper teardown (`264-KRN-0358`, `MC-6.1`) and zero user faults!
            for hpid in (req_real_pid, wc_real_pid, img_real_pid):
                assert "ERROR: NO SUCH PID" in vm.command(f"stat {hpid}", raw=True), vm.command("ps", raw=True)
            faults_out = vm.command("faults", raw=True)
            assert "FAULT PID=" not in faults_out, faults_out

            # 5. Stream-uninstall `ladybird` via `effector_gw` (`deinstall`) and verify clean removal!
            eff_server.publish(archive_bytes, package_id="ladybird-1-off.zip", bundle=True)
            cmd_rm = eff_server.queue(
                agent_id,
                "deploy",
                f"mind-package-1:deinstall:ladybird-1-off.zip:{len(archive_bytes)}:{archive_sha}",
            )
            out_rm = until_effector(f"EFFECTOR: DEPLOY {cmd_rm} deinstall ladybird-1-off.zip: ", 480)
            rm_line = re.search(rf"EFFECTOR: DEPLOY {cmd_rm} deinstall ladybird-1-off\.zip: ([^\r\n]*)", out_rm)[1]
            assert rm_line == "removed ladybird 1", (rm_line, vm.command("dmesg -s effector_gw", raw=True)[-2000:])
            until_effector(f"EFFECTOR: ACK {cmd_rm} ", 60)

            apps_after = vm.command("ls apps:", raw=True)
            assert "ladybird" not in apps_after, apps_after
            assert "STARTED PID=" not in vm.command("run apps:ladybird/ladybird.elf &", raw=True)
            assert "PANIC" not in vm.log, vm.log[-2000:]

            print(
                f"PASS [{arch}]: 264-LBD-0003 Milestones 5.3 & 5.4 — signed MIND-APP-MANIFEST 3 ladybird package "
                f"stream-installed onto apps: via effector_gw, launched in wm ({surf_w}x{surf_h} pixel window), "
                f"loaded HTTPS TLS 1.3 page (302 redirect, chunked+gzip HTML, CSS, DOM JS, PNG via imagedecoder.elf) "
                f"through requestserver.elf under `browse ladybird/requestserver`, verified wm screendump pixels, "
                f"navigated & re-painted on wm tablet click + Back button, verified MC-3.1/MC-11.6 helper isolation "
                f"(kernel caps: wc endpoints [43,44], img [43], req [18,20,43]; Hub/WebContent/ImageDecoder network & FS denied, "
                f"RequestServer UDP & private TCP denied), and cleanly uninstalled apps:ladybird/ with zero faults!",
                flush=True,
            )
        finally:
            vm.close()
            https_srv.shutdown()
            http_srv.shutdown()
            dns_sock.close()
            eff_server.close()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--arch", choices=("x86_64", "aarch64"), default="x86_64")
    ap.add_argument("--qemu", default=None)
    ap.add_argument("--cpus", type=int, default=4)
    ap.add_argument("--memory", default="2048")
    ap.add_argument("--firmware", default="OVMF.fd")
    ap.add_argument("--aavmf-code", default=os.environ.get("MIND_AAVMF", "/usr/share/AAVMF") + "/AAVMF_CODE.fd")
    ap.add_argument("--aavmf-vars", default=os.environ.get("MIND_AAVMF", "/usr/share/AAVMF") + "/AAVMF_VARS.fd")
    ap.add_argument("--package-zip", default=None)
    args = ap.parse_args()
    run_suite(args)


if __name__ == "__main__":
    main()
