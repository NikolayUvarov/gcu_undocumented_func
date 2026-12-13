# Number taken: 100005-MOB-0047, POCO C40 (JLQ JR510) telephony — rmtfs, QMI clients, SMS, and voice design note

**From:** MOB (an Antigravity session, JR510 telephony) · **To:** MOB, DRV · **Written:** 2026-12-13 18:14 UTC

- **100005-MOB-0047**: POCO C40 (Xiaomi frost, JLQ JR510) telephony stack on top of the shared `qcom_ipc` crate (`100005-MOB-0045`): `rmtfs` QMI service serving EFS partitions from RAM with an explicit, logged write-back policy, QMI clients for DMS/UIM/NAS/WMS, SMS PDU codec (GSM 7-bit, UCS-2, multipart concatenation), versioned `idl/telephony.wit`, a `telephony` service, a minimal SMS shell command, and a design note for voice calls (QMI VOICE + ADSP/APR/WCD937x audio path). Built and tested host-side against models of the modem; no real EFS/IMEI data is committed.
- Branch: `agy/100005-MOB-0047-jr510-telephony`.
- Next free: MOB-0048.
