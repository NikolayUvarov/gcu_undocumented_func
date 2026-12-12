// Captured boot timings for 205-DRV-0142; native hot-plug belongs to the later display driver.
STATIC UINT8 mMindEdid[256];
STATIC UINT32 mMindEdidSize;
STATIC BOOLEAN mMindWide;

STATIC BOOLEAN
MindEdidValid (CONST UINT8 *Bytes, UINTN Length)
{
  UINTN I;
  UINT8 Sum;
  if ((Length != 128) && (Length != 256)) { return FALSE; }
  if ((Bytes[0] != 0) || (Bytes[7] != 0)) { return FALSE; }
  for (I = 1; I < 7; I++) { if (Bytes[I] != 0xFF) { return FALSE; } }
  if ((Bytes[18] != 1) || (Bytes[19] < 3) || (Bytes[126] != Length / 128 - 1)) { return FALSE; }
  for (I = 0, Sum = 0; I < Length; I++) {
    Sum = (UINT8)(Sum + Bytes[I]);
    if ((I % 128 == 127) && (Sum != 0)) { return FALSE; }
  }
  return TRUE;
}

STATIC BOOLEAN
MindWideTiming (CONST UINT8 *Bytes, UINTN Length)
{
  CONST UINT8 *D;
  if (!MindEdidValid (Bytes, Length)) { return FALSE; }
  D = Bytes + 54;
  // Exact progressive DTD: 324 MHz, 3440/3488/3520/3600, 1440/1443/1448/1500, +H/-V.
  return D[0] == 0x90 && D[1] == 0x7E && D[2] == 0x70 && D[3] == 0xA0 && D[4] == 0xD0 &&
         D[5] == 0xA0 && D[6] == 0x3C && D[7] == 0x50 && D[8] == 0x30 && D[9] == 0x20 &&
         D[10] == 0x35 && D[11] == 0 && D[15] == 0 && D[16] == 0 && D[17] == 0x1A;
}

STATIC BOOLEAN
MindDdcRead (VOID)
{
  UINTN I, T, Length = 128;
  UINT8 Status;
  mMindEdidSize = 0;
  Wr8 (0x7E09, 0); // Reset the DDC master; the SFR clock is already 24 MHz.
  gBS->Stall (100);
  Wr8 (0x7E07, 0);
  Wr8 (0x7E0B, 0); Wr8 (0x7E0C, 221); // SCL high >=9.184 us at 24 MHz.
  Wr8 (0x7E0D, 0); Wr8 (0x7E0E, 245); // SCL low >=10.204 us at 24 MHz.
  Wr8 (0x7E05, 0); Wr8 (0x7E06, 0); // Keep completion/error status enabled for polling.
  Wr8 (0x0185, 3); // Mute the CPU interrupt, not the master's status source.
  Wr8 (0x7E00, 0x50); Wr8 (0x7E08, 0x30); Wr8 (0x7E0A, 0);
  for (I = 0; I < Length; I++) {
    Wr8 (0x0105, 3);
    Wr8 (0x7E01, (UINT8)I);
    Wr8 (0x7E04, 1);
    Status = 0;
    for (T = 0; T < 100; T++) {
      gBS->Stall (100);
      Status = Rd8 (0x0105) & 3;
      if (Status != 0) { break; }
    }
    Wr8 (0x0105, Status);
    if (Status != 2) { return FALSE; }
    mMindEdid[I] = Rd8 (0x7E03);
    if (I == 126) {
      if (mMindEdid[I] > 1) { return FALSE; }
      Length = 128 * (1 + mMindEdid[I]);
    }
  }
  if (!MindEdidValid (mMindEdid, Length)) { return FALSE; }
  mMindEdidSize = (UINT32)Length;
  return TRUE;
}

STATIC VOID
MindWideComposer (VOID)
{
  STATIC CONST UINT8 Timing[14] = {0x38,0x70,0x0D,0xA0,0,0xA0,5,0x3C,0x30,0,0x20,0,3,5};
  UINTN I;
  for (I = 0; I < sizeof (Timing); I++) { Wr8 (0x1000 + I, Timing[I]); }
  Wr8 (0x101B, 0); Wr8 (0x101C, 0); Wr8 (0x1029, 0); Wr8 (0x1030, 0);
}
