"""DDC failure and EDID admission tests; no hardware access."""
import base64
from pathlib import Path
import subprocess
import tempfile
import unittest


# The maintainer's current monitor capture, 2026-12-12, with serial bytes cleared.
EDID = 'AP///////wBSRxg0AAAAABYhAQOAUSN4LmT1rVBJqiITUFSlSwBxQIHAgYCVAKnAswDRANHAkH5woNCgPFAwIDUAKlwxAAAaAAAA/ABLUTM0QzE0NEMKICAgAAAA/QAwZTzeRAAKICAgICAgAAAA/wAgICAgICAgICAgICAgAeICA0fxUYECAwQFEBESExQfP11eX2BhIwkHB4MBAABnAwwAIAB4iGfYXcQBiIADbRoAAAIBMJDmAAAAAADjBeMB5gYHAWJiL1ZeAKCgoClQMCA1ACpcMQAAGvDScKDQoDxQMCA1ACpcMQAAGiTCAKCgoFVQIDA1ACpcMQAAHgAAYQ=='


class Display(unittest.TestCase):
    def test_ddc_and_exact_timing_with_faults(self):
        edid = bytearray(base64.b64decode(EDID))
        edid[113:126] = b' ' * 13
        edid[127] = (-sum(edid[:127])) & 255
        fixture = ','.join(str(b) for b in edid)
        source = r'''
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>
#include <assert.h>
#include <string.h>
#define STATIC static
#define CONST const
#define VOID void
#define TRUE true
#define FALSE false
typedef uint8_t UINT8;
typedef uint32_t UINT32;
typedef size_t UINTN;
typedef bool BOOLEAN;
static unsigned waits, operations, current, status, failure, lengths;
static uint8_t edid[256], regs[0x8000];
static void Stall(unsigned us) { assert(us==100); waits++; }
static struct {void (*Stall)(unsigned);} bs = {Stall}, *gBS=&bs;
static UINT8 Rd8(UINTN at) { return at==0x105 ? status : at==0x7e03 ? edid[current] : regs[at]; }
static void Wr8(UINTN at, UINT8 value) {
    regs[at]=value;
    if(at==0x105) status &= ~value;
    if(at==0x7e01) current=value;
    if(at==0x7e04) {assert(value==1);operations++;status=failure==1?0:failure==2?(regs[0x7e06]&0x44?0:1):(regs[0x7e05]&4?0:2);}
}
'''
        source += Path(__file__).with_name('display_mode.h').read_text()
        source += '\nstatic const uint8_t good[256]={' + fixture + '};\n'
        source += r'''
static void reset(void) {memcpy(edid,good,256); waits=operations=current=status=failure=0;}
int main(void) {
    reset();assert(MindDdcRead());assert(mMindEdidSize==256);assert(operations==256);
    assert(MindWideTiming(mMindEdid,mMindEdidSize));
    assert(regs[0x7e0c]==221 && regs[0x7e0e]==245 && regs[0x185]==3);
    MindWideComposer();assert(regs[0x1001]==0x70 && regs[0x1002]==13 && regs[0x1000]==0x38 && regs[0x101c]==0);
    for(unsigned i=0;i<256;i++) {
        reset();edid[i]^=1;assert(!MindDdcRead());assert(mMindEdidSize==0);
    }
    reset();edid[126]=2;assert(!MindDdcRead());assert(operations==127);
    reset();failure=1;assert(!MindDdcRead());assert(waits==101 && operations==1);
    reset();failure=2;assert(!MindDdcRead());assert(waits==2 && operations==1);
    reset();edid[56]--;edid[127]++;assert(MindDdcRead());assert(!MindWideTiming(mMindEdid,256));
    reset();edid[71]|=0x80;edid[127]-=0x80;assert(MindDdcRead());assert(!MindWideTiming(mMindEdid,256));
    assert(!MindEdidValid(good,127));assert(!MindEdidValid(good,255));
    return 0;
}
'''
        with tempfile.TemporaryDirectory() as temp:
            c = Path(temp) / 'test.c'; binary = Path(temp) / 'test'
            c.write_text(source)
            subprocess.run(['cc', '-std=c11', '-Wall', '-Wextra', '-Werror', '-Wno-unused-variable',
                            '-fsanitize=address,undefined', str(c), '-o', str(binary)], check=True)
            subprocess.run([str(binary)], check=True)


if __name__ == '__main__':
    unittest.main()
