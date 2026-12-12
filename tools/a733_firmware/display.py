"""Apply the bounded current-monitor boot-mode addition to the pinned platform."""
from pathlib import Path


def prepare_display(platform):
    package = platform / 'Platform/OrangePi/OrangePi4ProPkg'
    def once(text, before, after):
        if text.count(before) != 1:
            raise ValueError('Pinned display source changed: ' + before)
        return text.replace(before, after)

    dsc = package / 'OrangePi4Pro.dsc'
    s = dsc.read_text()
    s = once(s, 'PcdSunxiFramebufferBase|0xFE000000', 'PcdSunxiFramebufferBase|0xFC000000')
    s = once(s, 'PcdSunxiFramebufferSize|0x00800000      # 8 MB >= 1920x1080x4',
             'PcdSunxiFramebufferSize|0x02000000      # 32 MiB covers both candidate boot modes')
    dsc.write_text(s)

    hdmi = package / 'Drivers/SunxiHdmiDxe/SunxiHdmiDxe.c'
    s = hdmi.read_text()
    s = once(s, '#include <Guid/EventGroup.h>', '#include <Guid/EventGroup.h>\n'
             '#include <Protocol/GraphicsOutput.h>\n#include <Protocol/EdidActive.h>\n#include <Protocol/EdidDiscovered.h>')
    s = once(s, '//\n// Live Linux 1080p60 values', Path(__file__).with_name('display_mode.h').read_text() + '\n//\n// Live Linux 1080p60 values')
    s = once(s, '#define FB_W          1920', '#define FB_W          (mMindWide ? 3440U : 1920U)')
    s = once(s, '#define FB_H          1080', '#define FB_H          (mMindWide ? 1440U : 1080U)')
    s = s.replace('0x0437077f', '(((FB_H - 1) << 16) | (FB_W - 1))')
    s = once(s, '  BOOLEAN  Lock;\n\n  // 1.', '''  BOOLEAN  Lock;
  EFI_GRAPHICS_OUTPUT_PROTOCOL *Gop;
  EFI_HANDLE *Handles, GopHandle = NULL;
  UINTN Count;
  EFI_STATUS Status;
  STATIC EFI_EDID_ACTIVE_PROTOCOL Active;
  STATIC EFI_EDID_DISCOVERED_PROTOCOL Discovered;

  Status = gBS->LocateHandleBuffer (ByProtocol, &gEfiGraphicsOutputProtocolGuid, NULL, &Count, &Handles);
  if (EFI_ERROR (Status)) { return Status; }
  for (I = 0; I < Count; I++) {
    Status = gBS->HandleProtocol (Handles[I], &gEfiGraphicsOutputProtocolGuid, (VOID **)&Gop);
    if (!EFI_ERROR (Status) && Gop->Mode->FrameBufferBase == PcdGet64 (PcdSunxiFramebufferBase) &&
        Gop->Mode->FrameBufferSize >= 3440U * 1440U * 4U) { GopHandle = Handles[I]; break; }
  }
  gBS->FreePool (Handles);
  if (GopHandle == NULL) { return EFI_UNSUPPORTED; }

  // 1.''')
    s = once(s, '  // 5. DW: PHY standby,', '''  Wr8Mask (PHY_CONF0, BIT2, TRUE);
  gBS->Stall (1000);
  mMindWide = MindDdcRead () && MindWideTiming (mMindEdid, mMindEdidSize);
  DEBUG ((DEBUG_ERROR, "MIND HDMI: EDID %u BYTES; %ux%u; %a\\n", mMindEdidSize, FB_W, FB_H,
          mMindWide ? "CAPTURED LINUX TIMING, PLL 297375 KHZ, ABOUT 55 HZ" : "1080P FALLBACK: NO MATCHING DTD"));

  // 5. DW: PHY standby,''')
    s = once(s, '  Wr8 (MC_FLOWCTRL, 0x00);', '  if (mMindWide) { MindWideComposer (); }\n  Wr8 (MC_FLOWCTRL, 0x00);')
    s = once(s, '(0x0FU << 16) | (0x5AU << 8)', '(mMindWide ? 0x0007B602U : 0x000F5A00U)')
    s = once(s, 'MmioWrite32 (TPHY + 0x2C, 0x80000000);', 'MmioWrite32 (TPHY + 0x2C, mMindWide ? 0 : 0x80000000);')
    for before, after in [('0x06, 0x0001', '0x06, mMindWide ? 0x0000 : 0x0001'),
                          ('0x10, 0x2080', '0x10, mMindWide ? 0x3041 : 0x2080'),
                          ('0x11, 0x020A', '0x11, mMindWide ? 0x0205 : 0x020A'),
                          ('0x19, 0x0007', '0x19, mMindWide ? 0x0004 : 0x0007'),
                          ('0x0E, 0x8160', '0x0E, mMindWide ? 0x8040 : 0x8160'),
                          ('0x09, 0x8188', '0x09, mMindWide ? 0x8E85 : 0x8188')]: s = once(s, before, after)
    for offset, narrow, wide in [(0x88,0x07000000,0x06000000),(0x98,0x8ca,0xbb8),
        (0x9c,0x077f0437,0x0d6f059f),(0xa0,0x089700bf,0x0e0f006f),
        (0xa4,0x08ca0028,0x0bb80038),(0xa8,0x002b0004,0x001f0004),
        (0x304,0x00466000,0x005dd000),(0x308,0x00465000,0x005dc000)]:
        s = once(s, f'MmioWrite32 (TCON_TV + 0x{offset:03x}, 0x{narrow:08x});',
                 f'MmioWrite32 (TCON_TV + 0x{offset:03x}, mMindWide ? 0x{wide:08x} : 0x{narrow:08x});')
    s = once(s, '  if (DeStage2 () == EFI_SUCCESS) {', '''  Gop->Mode->Info->HorizontalResolution = FB_W;
  Gop->Mode->Info->VerticalResolution = FB_H;
  Gop->Mode->Info->PixelsPerScanLine = FB_W;
  for (I = 0; I < (UINTN)FB_W * FB_H; I++) {
    ((volatile UINT32 *)(UINTN)Gop->Mode->FrameBufferBase)[I] = 0xFF000000;
  }
  WriteBackInvalidateDataCacheRange ((VOID *)(UINTN)Gop->Mode->FrameBufferBase, (UINTN)FB_PITCH * FB_H);
  if (DeStage2 () == EFI_SUCCESS) {
    if (mMindEdidSize != 0) {
      Active.SizeOfEdid = Discovered.SizeOfEdid = mMindEdidSize;
      Active.Edid = Discovered.Edid = mMindEdid;
      gBS->InstallMultipleProtocolInterfaces (&GopHandle, &gEfiEdidActiveProtocolGuid, &Active,
          &gEfiEdidDiscoveredProtocolGuid, &Discovered, NULL);
    }''')
    s = once(s, '"HDMI: up - 1920x1080p60, framebuffer %lx via DE352 VCH0\\n", mFb',
             '"HDMI: up - %ux%u, framebuffer %lx via DE352 VCH0\\n", FB_W, FB_H, mFb')
    hdmi.write_text(s)
    inf = hdmi.with_suffix('.inf')
    s = inf.read_text()
    s = once(s, '[Depex]\n  TRUE', '[Depex]\n  gEfiGraphicsOutputProtocolGuid')
    s += '\n[Protocols]\n  gEfiGraphicsOutputProtocolGuid\n  gEfiEdidActiveProtocolGuid\n  gEfiEdidDiscoveredProtocolGuid\n'
    inf.write_text(s)
