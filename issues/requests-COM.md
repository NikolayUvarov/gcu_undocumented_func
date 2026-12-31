# Requests for the communication clients' track (COM), not numbered yet

**Owner:** `COM` · **Status:** one waiting (NET, 2026-12-30)

The track numbers its own tasks (`NNN-COM-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file.

## Plain HTTP through the proxy in the proxy-only mode (from `NET`, 2026-12-30)

**For:** [104000-NET-0123](../issues-done/104000-NET-0123-clients-through-the-proxy.done) · **Priority:** P2

In the proxy-only mode a program's flow reaches the proxy alone. HTTPS through `tls` needs no change in a client: `resolve` answers address 0, and `tls` tunnels by the name it is given. Plain `http://` does:

- **`www`:** where it connects with `socket::tcp_connect(STACK, address, url.port, …)`, take the address and port from `mind::proxy::way(STACK, &mut url, address)`. It gives the proxy's when the flow has one, and marks the URL, so that `mind::http` names it whole in the request. Without a proxy nothing changes. `download/src/main.rs` shows it.
- **`tgtxt`** over MTProto is raw TCP and has no way out in the mode; its Bot API goes over HTTPS and does.
