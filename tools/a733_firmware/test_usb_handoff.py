"""Execute the firmware's bounded USB handoff against register models."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class Handoff(unittest.TestCase):
    def test_halt_before_power_is_retained(self):
        source = r'''
#include <assert.h>
#include <stdint.h>
#include <stdbool.h>
typedef uint32_t UINT32;
typedef uintptr_t UINTN;
typedef bool BOOLEAN;
#define STATIC static
#define VOID void
#define TRUE true
#define FALSE false
#define BIT0 1u
#define BIT2 4u
#define BIT3 8u
#define BIT11 2048u
#define DWC3_BASE 0x06a00000u
static uint32_t id, gctl, cap, cmd, status;
static unsigned writes, waits, ready;
static uint32_t ecap, ecmd, estatus, orev, octrl, ocmd;
static unsigned ewait, oready, owait;
#define EHCI_BASE 0x04200000u
static UINT32 MmioRead32(UINTN at) {
    if (at >= EHCI_BASE && at < EHCI_BASE+0x1000) {
        switch (at-EHCI_BASE) {
        case 0: return ecap;
        case 0x10: return ecmd;
        case 0x14: return waits >= ewait ? (ecmd & 1 ? 0 : 0x1000) : estatus;
        case 0x400: return orev;
        case 0x404: return octrl;
        case 0x408: if (waits >= owait+oready) { octrl=0xc0; return 0; } return ocmd;
        default: assert(0); return 0;
        }
    }
    switch (at-DWC3_BASE) {
    case 0: return cap;
    case 0xc120: return id;
    case 0xc110: return gctl;
    case 0x40: return cmd;
    case 0x44: return waits >= ready ? 1 : status;
    default: assert(0); return 0;
    }
}
static void MmioWrite32(UINTN at, UINT32 value) {
    writes++;
    if (at >= EHCI_BASE && at < EHCI_BASE+0x1000) {
        switch (at-EHCI_BASE) {
        case 0x10: ecmd=value; return;
        case 0x18: assert(value==0); return;
        case 0x414: assert(value==0xffffffff); return;
        case 0x404: octrl=value; return;
        case 0x408: assert(value==1); ocmd=value; owait=waits; return;
        default: assert(0);
        }
    }
    assert(at==DWC3_BASE+0x40); cmd=value;
}
static void MicroSecondDelay(unsigned us) { assert(us==100); waits++; }
'''
        source += Path(__file__).with_name('usb_handoff.h').read_text()
        source += r'''
static void setup(void) {
    id=0x3331310a; gctl=0x30c11004; cap=0x01100040; cmd=0x800d;
    status=0; writes=waits=0; ready=3;
    ecap=0x01000010; ecmd=0x10071; estatus=0xc000; orev=0x10;
    octrl=0xbc; ocmd=0; ewait=2; oready=3; owait=0;
}
int main(void) {
    setup(); assert(MindDwc3Handoff()); assert(cmd==0x8000 && writes==1 && waits==3);
    setup(); ready=1000; assert(!MindDwc3Handoff()); assert(waits==200);
    setup(); status=BIT0|BIT11; ready=1000; assert(!MindDwc3Handoff());
    setup(); status=0xffffffff; assert(!MindDwc3Handoff()); assert(waits==0);
    setup(); gctl=0x2000; assert(!MindDwc3Handoff()); assert(writes==0);
    setup(); id=0; assert(!MindDwc3Handoff()); assert(writes==0);
    setup(); cap=0; assert(!MindDwc3Handoff()); assert(writes==0);
    setup(); cmd=0xffffffff; assert(!MindDwc3Handoff()); assert(writes==0);
    setup(); assert(MindEhciHandoff(EHCI_BASE)); assert(ecmd==0x10000 && octrl==0xc0 && writes==6 && waits==5);
    setup(); ewait=1000; assert(!MindEhciHandoff(EHCI_BASE)); assert(waits==200 && writes==2);
    setup(); ewait=1000; estatus=0; assert(!MindEhciHandoff(EHCI_BASE)); assert(waits==200 && writes==3);
    setup(); oready=1000; assert(!MindEhciHandoff(EHCI_BASE)); assert(waits==202);
    setup(); ewait=1000; estatus=0xffffffff; assert(!MindEhciHandoff(EHCI_BASE)); assert(waits==0);
    setup(); ewait=1000; estatus=0xd000; ecmd=0x10000; assert(MindEhciHandoff(EHCI_BASE));
    setup(); ecap=0; assert(!MindEhciHandoff(EHCI_BASE)); assert(writes==0);
    setup(); orev=0; assert(!MindEhciHandoff(EHCI_BASE)); assert(writes==0);
    setup(); ecmd=0xffffffff; assert(!MindEhciHandoff(EHCI_BASE)); assert(writes==0);
}
'''
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'test.c').write_text(source)
            subprocess.run(['cc', '-std=c11', '-Wall', '-Wextra', '-Werror',
                            str(root / 'test.c'), '-o', str(root / 'test')], check=True)
            subprocess.run([str(root / 'test')], check=True)


if __name__ == '__main__':
    unittest.main()
