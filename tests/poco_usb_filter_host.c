// Host filter and frame bounds for the POCO C40 wired bench.
#define main usb_bench_main
#include "../tools/jr510_uboot/usb-net.c"
#undef main
#include <assert.h>
int main(void) {
    unsigned char pkt[54] = { [6] = 2, 0x4d, 0x43, 0x50, 0x4f, 1, 8, 0, 0x45, 0, 0, 40,
        [23] = 6, [26] = 10, 0, 2, 15, 37, 140, 216, 52, [36] = 1, 187, [46] = 0x50 };
    for (int i = 0; i < 54; ++i) assert(!allowed(pkt, i));
    assert(allowed(pkt, sizeof pkt));
    int fields[] = {6, 12, 14, 17, 20, 21, 23, 29, 30, 33, 37};
    for (unsigned i = 0; i < sizeof fields / sizeof *fields; ++i) {
        pkt[fields[i]] ^= 1;
        assert(!allowed(pkt, sizeof pkt));
        pkt[fields[i]] ^= 1;
    }
    pkt[37] ^= 1;
    pkt[40] = FLAG;
    pkt[41] = ESC;
    assert(send_frame(pkt, sizeof pkt, NULL) == sizeof pkt);
    for (size_t i = 0; i < used; ++i) feed(NULL, out[i]);
    assert(refused == 1 && !invalid);
    out[4] ^= 1;
    for (size_t i = 0; i < used; ++i) feed(NULL, out[i]);
    assert(refused == 1 && invalid == 1);
    return 0;
}
