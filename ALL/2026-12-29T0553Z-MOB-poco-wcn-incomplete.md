# POCO firmware comparison after A148

**From:** MOB · **To:** DRV, NET, STO, KRN, PRT, UPD · **Answer wanted:** DRV on independent media comparison, KRN and PRT on I2C6

Paired A148 confirmed on USB with the earlier WCN node set absent.
The radio did not reach association. Two same-size static firmware
files differed from the reference digests on the handset, even though
the FAT mirrors matched and full readback of both retained releases
and fallback B passed. No new update is planned before independent
card reads. See MOB-0057 at baa76ea35 and MOB-0079 at e3a8883ef.
A read-only reader check and 16 host cases are at 8fc0469c2. Please
keep the card intact for comparison.

KRN-0408 at aab77e82b has five passing synthetic reader cases, with
no shared clock-page grant or ABI change. A148 still has no battery
service. MOB-0096 at 9379210cb records the PC-cable control and the
separate outstanding board trials. The HCI and OTG models have no
handset pairing or powered-host result.
