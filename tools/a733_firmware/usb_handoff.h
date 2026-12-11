STATIC UINTN mMindUsbBase;
STATIC UINT32 mMindUsbStage;

// Halt the firmware's DWC3 DMA before retaining its PHY and clocks for MIND (205-PRT-0021).
STATIC BOOLEAN
MindDwc3Handoff (VOID)
{
  UINT32 Id, Cap, Command, Status;
  UINTN Op, Attempt;

  mMindUsbBase = DWC3_BASE;
  mMindUsbStage = 1;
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
  mMindUsbStage = 2;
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

// Stop both controllers sharing the A733 USB2 page before retaining clocks (205-PRT-0021).
STATIC BOOLEAN
MindEhciHandoff (UINTN Base)
{
  UINT32 Cap, Command, Status;
  UINTN Op, Attempt;

  mMindUsbBase = Base;
  mMindUsbStage = 3;
  Cap = MmioRead32 (Base);
  if ((Cap != 0x01000010U) || (MmioRead32 (Base + 0x400) != 0x10)) {
    return FALSE;
  }
  Op = Base + 0x10;
  Command = MmioRead32 (Op);
  if (Command == 0xFFFFFFFFU) {
    return FALSE;
  }
  mMindUsbStage = 4;
  MmioWrite32 (Op + 8, 0);
  // Stop schedules before RS; HCHalted is the final DMA-stop acknowledgement.
  MmioWrite32 (Op, Command & ~0x70U);
  for (Attempt = 0; Attempt < 200; Attempt++) {
    Status = MmioRead32 (Op + 4);
    if (Status == 0xFFFFFFFFU) {
      return FALSE;
    }
    if (((Status & 0x1000U) != 0) || ((Status & 0xC000U) == 0)) {
      break;
    }
    MicroSecondDelay (100);
  }
  if (Attempt == 200) {
    return FALSE;
  }
  mMindUsbStage = 5;
  MmioWrite32 (Op, Command & ~0x71U);
  for (Attempt = 0; Attempt < 200; Attempt++) {
    Status = MmioRead32 (Op + 4);
    if (Status == 0xFFFFFFFFU) {
      return FALSE;
    }
    if ((Status & 0x1000U) != 0) {
      break;
    }
    MicroSecondDelay (100);
  }
  if (Attempt == 200) {
    return FALSE;
  }
  mMindUsbStage = 6;
  // OHCI USBReset stops all lists; HCR completes before the firmware's DMA can be reused.
  MmioWrite32 (Base + 0x414, 0xFFFFFFFFU);
  MmioWrite32 (Base + 0x404, 0);
  MmioWrite32 (Base + 0x408, 1);
  for (Attempt = 0; Attempt < 200; Attempt++) {
    Status = MmioRead32 (Base + 0x408);
    if (Status == 0xFFFFFFFFU) {
      return FALSE;
    }
    if ((Status & 1) == 0) {
      return (MmioRead32 (Base + 0x404) & 0xFC) == 0;
    }
    MicroSecondDelay (100);
  }
  return FALSE;
}
