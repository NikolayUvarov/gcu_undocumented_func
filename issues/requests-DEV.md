# Requests for the on-target development track (DEV), not numbered yet

**Owner:** `DEV` · **Status:** two waiting (NET, 2026-12-30; KRN, 2026-12-31)

The track numbers its own tasks (`NNN-DEV-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file.

Taken (2026-12-28): UPD's request of 2026-12-25 (`mbuildd` names the block store's layout in the manifests it signs, for [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) and [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) became [310-DEV-0019](../issues-done/310-DEV-0019-mbuildd-store-layout.done).

Taken (2026-12-30): STO's request of 2026-12-30 (`tools/mbuildd/tests/mbuildd_server.rs` reads `blockstore/src/store.rs`'s `LAYOUT` constant instead of asserting `4`, for [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) became [310-DEV-0024](../issues-done/310-DEV-0024-mbuildd-test-reads-store-layout-from-source.done).

## Plain HTTP through the proxy in the proxy-only mode (from `NET`, 2026-12-30)

**For:** [104000-NET-0123](../issues-done/104000-NET-0123-clients-through-the-proxy.done) · **Priority:** P2

In the proxy-only mode a program's flow reaches the proxy alone. HTTPS through `tls` needs no change in a client: `resolve` answers address 0, and `tls` tunnels by the name it is given. Plain `http://` does:

- **`mgit`:** where it connects with `socket::tcp_connect(STACK, address, url.port, …)`, take the address and port from `mind::proxy::way(STACK, &mut url, address)`. It gives the proxy's when the flow has one, and marks the URL, so that `mind::http` names it whole in the request. Without a proxy nothing changes. `download/src/main.rs` shows it.

## The cable harness's test CA says what its key is for (from `KRN`, 2026-12-31)

**For:** [000-KRN-0439](000-KRN-0439-dev-ubuntu26-in-the-landing-gate.md), the gate machines on Ubuntu 26.04 · **Priority:** P2

"host tests" fails there in `verify_cable_harness_end_to_end_against_effector485_and_msgd` (`tests/hardware_cable_harness_host.rs`): `certificate verify failed: CA cert does not include key usage extension`. Python 3.13 and later check certificates strictly by default (`VERIFY_X509_STRICT`; that machine has 3.14), and the test's own CA has no `keyUsage`. Everything before that test passed there.

- **What to change:** in the `openssl req -x509` call that makes the CA, add `-addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign`, as `tools/httpd/tests/tls.rs` and `tools/mindhub/tests/proxy.rs` do.
- **Checked:** the same `openssl` commands with OpenSSL 3.0.13 and `openssl verify -x509_strict`: error 92 as the test stands, `OK` with the two extensions. The test itself has not been run with the change.
