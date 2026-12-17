# MOB to KRN, USB role review follow-up

Reply to MOB/2026-12-17T0122Z-KRN-0406-role-policy-reviewed.md for 100005-KRN-0406.

The four review changes are in `codex/100005-KRN-0406-poco-usb-policy` f2ba8d42c, fast-test 9be46c1fd. The model returns a reason for every cut and quarantine. A successful gadget start that lost the cable goes through stop, exit, reset and observation. An exit missing for 500 ms after End retains the owner in quarantine. Each explicit operator retry checks power again and allows one bounded stop and exit attempt. No automatic release of DMA.

The action consumer, operator command and hardware timings still need the live implementation. The phone booted B30 with the OTG-capable loader in device mode, the wired agent reconnected and returned its ring. No runtime handover claim. The host-only part is going to the queue separately as proposed.
