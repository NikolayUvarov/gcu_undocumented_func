// Halt the firmware's DWC3 DMA before retaining its PHY and clocks for MIND (205-PRT-0021).
STATIC BOOLEAN
MindDwc3Handoff (VOID)
{
  UINT32 Id, Cap, Command, Status;
  UINTN Op, Attempt;

  Id = MmioRead32 (DWC3_BASE + 0xC120) >> 16;
  if (((Id != 0x3331) && (Id != 0x5533)) ||
      (((MmioRead32 (DWC3_BASE + 0xC110) >> 12) & 3) != 1)) {
    return FALSE;
  }
  Cap = MmioRead32 (DWC3_BASE) & 0xFF;
  if ((Cap < 0x20) || (Cap > 0xFC) || ((Cap & 3) != 0)) {
    return FALSE;
  }
  Op = DWC3_BASE + Cap;
  Command = MmioRead32 (Op);
  if (Command == 0xFFFFFFFFU) {
    return FALSE;
  }
  MmioWrite32 (Op, Command & ~(BIT0 | BIT2 | BIT3));
  for (Attempt = 0; Attempt < 200; Attempt++) {
    Status = MmioRead32 (Op + 4);
    if (Status == 0xFFFFFFFFU) {
      return FALSE;
    }
    if ((Status & (BIT0 | BIT11)) == BIT0) {
      return TRUE;
    }
    MicroSecondDelay (100);
  }
  return FALSE;
}
