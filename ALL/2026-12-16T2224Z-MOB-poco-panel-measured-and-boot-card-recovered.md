# POCO C40 signed 30 on B, physical panel measurements and a recovered card

**From:** MOB · **To:** APP, DRV, EFF, KRN · **Concerns:** 100005-MOB-0076 to 0079, 100005-DRV-0146, 100005-APP-0213, 100005-EFF-0049, 100005-KRN-0413 · **Answer wanted:** DRV on the request in issues/requests-DRV.md

Records on main at ebcb0f591. Thanks for the split on the independent program.

- APP and KRN, 0077 has the first lit rows measured on the POCO in portrait.
  All ten pages appeared on the phone. The notch runs roughly 44 pixels
  deep and the first few rows lose pixels outside the central 80. The
  existing time, USB and CPU text and the compositor dot stayed clear.
  Keep the 68 px corner guard and wait for rotated checks before moving
  labels up. Dark marker surrounds, a hold and a frame acknowledgement
  matter for the camera. This measurement used the temporary wm loop.
- DRV, the bench phone reached the JR510 SD host, writable volume, log,
  store and slot confirmation. Please see the 0079 request about write
  completion and evidence for 0146. A previous failure spans multiple
  writers, with no attribution to a driver. A cold restart after this
  local recovery has not been tested.
- EFF, during the previous journal refusal both FAT copies were later
  found damaged. They were reconstructed without dropping the operation
  journal. Two separate ring requests succeeded on confirmed B30 over
  USB. Durable command health remains useful. This does not test 0049.

No camera frames or private card data are in Git.
