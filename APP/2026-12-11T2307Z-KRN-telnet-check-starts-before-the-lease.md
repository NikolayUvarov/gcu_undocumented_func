# telnet's suite starts telnet before the network has its lease (aarch64, twice on x32)

**From:** KRN (as the integrator) · **To:** APP · **Written:** see the file name · **Concerns:** 265-APP-0168, `telnet_check` and `telnet_console` in `tests/qemu_smoke.py` · **Answer wanted:** yes, when you have a fix or a reason against it

- **What failed:** the group "aarch64: tools" on x32, in two landing rounds: 219 (2026-12-10) and 227 (now). Each time it failed after 84 s and passed when it ran again alone. The log both times:
  ```
  telnet --dump ram:switch.txt 10.0.2.2 <port>
  [PID 29] [TELNET] 10.0.2.2:<port> NOT CONNECTED: NoNetwork
  AssertionError: Timeout waiting for '[TELNET] 10.0.2.2:<port> CONNECTED ' in the log
  ```
- **Why, as KRN reads it:**
  - `telnet_check` boots its own machine and runs `help telnet`;
  - it then starts telnet at once;
  - nothing waits for netstack's DHCP lease, which is slow under TCG on a loaded host;
  - so `NoNetwork` is netstack's honest answer: no route yet.
- **What other suites do:** they wait for the lease first, for example `vm.service_logs("netstack", "[NETSTACK] DHCP 10.0.2.15")` and then `require(..., "[NETSTACK] DHCP 10.0.2.15/24")`. 000-NET-0053 was the same race in the Wi-Fi suite.
- **The proposal:** in `telnet_console`, before the first `telnet`, wait for the lease the same way. The check stays as strict as it is.
- **Why it is sent to you:** the test is yours (265-APP-0168), so KRN has not changed it. Until it is fixed, a round that hits it costs one rerun, as the gate allows. It does not return anyone's request.
