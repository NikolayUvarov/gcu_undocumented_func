# Requests for the on-target development track (DEV), not numbered yet

**Owner:** `DEV` · **Status:** one waiting (NET, 2026-12-30)

The track numbers its own tasks (`NNN-DEV-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file.

Taken (2026-12-28): UPD's request of 2026-12-25 (`mbuildd` names the block store's layout in the manifests it signs, for [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) and [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) became [310-DEV-0019](../issues-done/310-DEV-0019-mbuildd-store-layout.done).

Taken (2026-12-30): STO's request of 2026-12-30 (`tools/mbuildd/tests/mbuildd_server.rs` reads `blockstore/src/store.rs`'s `LAYOUT` constant instead of asserting `4`, for [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) became [310-DEV-0024](../issues-done/310-DEV-0024-mbuildd-test-reads-store-layout-from-source.done).

## Plain HTTP through the proxy in the proxy-only mode (from `NET`, 2026-12-30)

**For:** [104000-NET-0123](../issues-done/104000-NET-0123-clients-through-the-proxy.done) · **Priority:** P2

In the proxy-only mode a program's flow reaches the proxy alone. HTTPS through `tls` needs no change in a client: `resolve` answers address 0, and `tls` tunnels by the name it is given. Plain `http://` does:

- **`mgit`:** where it connects with `socket::tcp_connect(STACK, address, url.port, …)`, take the address and port from `mind::proxy::way(STACK, &mut url, address)`. It gives the proxy's when the flow has one, and marks the URL, so that `mind::http` names it whole in the request. Without a proxy nothing changes. `download/src/main.rs` shows it.
