// SPDX-License-Identifier: GPL-2.0
// Host checks for the JR510 probe. Include the generated header from the U-Boot work tree.
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;

static u16 get16(const u8 *p)
{
	return p[0] | ((u16)p[1] << 8);
}

#include "files/board/jlq/jr510/wlfw_probe.h"
#include "wlfw_requests.h"
static u32 get32(const u8 *p)
{
	return (u32)get16(p) | ((u32)get16(p + 2) << 16);
}

#include "files/board/jlq/jr510/htc_probe.h"

#define RMTFS_DMA_BASE 0xb4000000UL
#define RMTFS_DMA_SIZE 0x300000UL
#include "files/board/jlq/jr510/rmtfs_probe.h"

static void check_storage(void)
{
	struct storage_peer peer = { 0 };
	u8 open[] = { 0, 1, 0, 1, 0, 18, 0, 1, 15, 0, '/', 'b', 'o', 'o', 't', '/',
		      'm', 'o', 'd', 'e', 'm', '_', 'f', 's', '1' };
	u8 alloc[] = { 0, 2, 0, 4, 0, 14, 0, 1, 4, 0, 1, 0, 0, 0, 2, 4, 0, 0, 0, 0x30, 0 };
	u8 io[] = { 0, 3, 0, 3, 0, 31, 0, 1, 4, 0, 2, 0, 0, 0, 2, 1, 0, 0,
		    3, 13, 0, 1, 2, 0, 0, 0, 0, 4, 0, 0xb4, 0xfe, 0x17, 0, 0, 4, 1, 0, 1 };

	assert(!storage_request(&peer, 0, 14, alloc, sizeof(alloc)));
	assert(storage_request(&peer, 0, 14, open, sizeof(open)));
	assert(!storage_request(&peer, 0, 15, open, sizeof(open)));
	open[24] = '2';
	assert(storage_request(&peer, 0, 15, open, sizeof(open)));
	assert(!storage_request(&peer, 0, 14, open, sizeof(open)));
	assert(!storage_request(&peer, 0, 15, io, sizeof(io)));
	assert(storage_request(&peer, 0, 16, alloc, sizeof(alloc)));
	assert(!storage_request(&peer, 1, 14, io, sizeof(io)));
	assert(storage_request(&peer, 0, 17, io, sizeof(io)));
	for (u32 i = 0; i < sizeof(io); i++)
		assert(!storage_request(&peer, 0, 15, io, i));
	io[37] = 2;
	assert(!storage_request(&peer, 0, 15, io, sizeof(io)));
	io[37] = 0;
	io[30]++;
	assert(!storage_request(&peer, 0, 15, io, sizeof(io)));
	io[30]--;
	io[29] = 0;
	assert(!storage_request(&peer, 0, 15, io, sizeof(io)));
	io[29] = 0xb4;
	io[34] = 1;
	assert(!storage_request(&peer, 0, 15, io, sizeof(io)));
}

static void check_survey_bss(void)
{
	struct survey_stats s = { 0 };
	u8 p[120] = {1, 0, 112, 0, 0, 0, 0, 0, 1, 112, 0, 0, 40, 0, 44, 0, 8};
	u8 *f = p + 60;
	u8 ies[24] = {0, 1, 'x', 3, 1, 8, 48, 1, 1, 221, 4, 0, 80, 242, 1, 9, 7};
	u32 i;

	f[0] = 0x80;
	f[16] = 2;
	p[32] = p[56] = 60;
	p[58] = 17;
	memcpy(f + 36, ies, sizeof(ies));
	assert(!survey_event(p, sizeof(p), &s));
	p[16] = 143;
	p[17] = 9;
	assert(!survey_event(p, sizeof(p), &s));
	assert(s.beacons == 2 && s.valid == 2 && s.count == 1);
	for (i = 1; i <= 32; i++) {
		f[21] = i;
		assert(!survey_event(p, sizeof(p), &s));
	}
	assert(s.valid == 34 && s.count == 32 && s.overflow == 1);
	f[21] = 0;
	assert(!survey_event(p, sizeof(p), &s) && s.overflow == 1);
	p[36] = 1;
	assert(!survey_event(p, sizeof(p), &s) && s.valid == 35);
	for (i = 0; i < 38; i++)
		assert(!survey_elements(f, i, 8));
	assert(!survey_elements(f, 59, 8) && !survey_elements(f, 60, 6));
	f[51] = 0;
	assert(!survey_elements(f, 60, 8));
	f[51] = 48;
	assert(!survey_elements(f, 60, 8));
	f[51] = 3;
	f[52] = 1;
	f[53] = 8;
	assert(!survey_elements(f, 54, 8));
	memcpy(f + 51, f + 45, 6);
	assert(!survey_elements(f, 57, 8));
	f[16] = 1;
	assert(!survey_elements(f, 51, 8));
}

static void check_survey(void)
{
	u8 done[40] = {1, 0, 32, 0, 0, 0, 0, 0, 1, 48, 0, 0, 24, 0, 36, 0, 2};
	u8 beacon[96] = {1, 0, 88, 0, 0, 0, 0, 0, 1, 112, 0, 0, 40, 0, 44, 0, 8};
	struct survey_stats stats = { 0 };
	u32 i;

	u8 notice[28] = {1, 2, 20, 0, 8, 0, 0, 0, 31, 64, 0, 0, 4, 0, 24, 3};
	bool credit = false;

	u8 grant[16] = {0, 2, 8, 0, 8, 0, 0, 0, 1, 4, 0, 0, 1, 1, 0, 0};

	u8 version[12] = {2, 0, 4, 0, 0, 0, 0, 0, 0, 11, 3, 0};

	assert(wcn_rx_slot(0) == 0 && wcn_rx_slot(63) == 63);
	assert(wcn_rx_slot(64) == 0 && wcn_rx_slot(255) == 63);
	assert(sizeof(htt_version) == 12 && htt_version[0] == 2 && get16(htt_version + 2) == 4);
	assert(!get32(htt_version + 8));
	assert(sizeof(htt_ring) == 56 && htt_ring[0] == 2 && htt_ring[5] == 1);
	assert(get32(htt_ring + 8) == 258 && get32(htt_ring + 12) == 0xb7010000);
	assert(get32(htt_ring + 20) == 0xb7010400 && get16(htt_ring + 28) == 128);
	assert(get16(htt_ring + 30) == 2048 && get16(htt_ring + 34) == 127);
	assert(get16(htt_ring + 36) == 74 && get16(htt_ring + 38) == 90);
	assert(htt_reply(version, 12) && !htt_reply(version, 11));
	version[10] = 4;
	assert(!htt_reply(version, 12));
	version[10] = 2;
	version[0] = 1;
	assert(!htt_reply(version, 12));
	assert(survey_credit(grant, 16, &credit) && credit);
	credit = false;
	grant[12] = 2;
	assert(!survey_credit(grant, 16, &credit) && !credit);
	notice[20] = notice[24] = notice[25] = 1;
	notice[21] = 4;
	assert(survey_event(notice, 28, &stats) == 0 && stats.beacons == 0);
	assert(survey_credit(notice, 28, &credit) && credit);
	assert(!survey_credit(notice, 28, &credit));
	credit = false;
	notice[25] = 2;
	assert(!survey_credit(notice, 28, &credit) && !credit);
	notice[21] = 8;
	assert(!survey_credit(notice, 28, &credit) && !credit);
	notice[12] = 12;
	assert(survey_event(notice, 28, &stats) < 0);
	assert(sizeof(wmi_station) == 36 && get32(wmi_station + 8) == 0x5001);
	assert(get32(wmi_station + 20) == 2 && get16(wmi_station + 14) == 86);
	assert(sizeof(wmi_channel) == 136 && get32(wmi_channel + 8) == 0x3003);
	assert(get32(wmi_channel + 28) == 2412 && get32(wmi_channel + 84) == 2447 && get32(wmi_channel + 40) == 0x281);
	assert(get32(wmi_passive + 32) == 11 && get32(wmi_passive + 40) == 320);
	assert(get32(wmi_passive + 84) == 1 && get16(wmi_passive + 140) == 8);
	assert(get32(wmi_passive + 144) == 0xffffffff && get32(wmi_passive + 148) == 0xffff);
	assert(sizeof(wmi_passive) == 156 && get32(wmi_passive + 8) == 0x3001);
	assert(get32(wmi_passive + 72) == 0x31 && get32(wmi_passive + 80) == 4);
	assert(get32(wmi_passive + 128) == 2447 && !get32(wmi_passive + 96));
	done[28] = done[32] = 1;
	done[29] = done[33] = 0xa0;
	assert(survey_event(done, sizeof(done), &stats) == 1);
	done[16] = 1;
	assert(survey_event(done, sizeof(done), &stats) == 2);
	done[16] = 8;
	assert(survey_event(done, sizeof(done), &stats) < 0);
	done[24] = 143;
	done[25] = 9;
	assert(survey_event(done, sizeof(done), &stats) == 3);
	done[16] = 2;
	for (i = 0; i < sizeof(done); i++)
		assert(survey_event(done, i, &stats) < 0);
	for (i = 16; i < 40; i += 4) {
		if (i == 24)
			continue;
		done[i]++;
		assert(survey_event(done, sizeof(done), &stats) < 0);
		done[i]--;
	}
	beacon[32] = beacon[56] = 36;
	beacon[58] = 17;
	beacon[60] = 0x80;
	for (i = 8; i < sizeof(beacon); i++) {
		beacon[2] = i - 8;
		assert(survey_event(beacon, i, &stats) < 0);
	}
	beacon[2] = 88;
	assert(survey_event(beacon, 96, &stats) == 0 && stats.beacons == 1);
	beacon[16] = 7;
	assert(survey_event(beacon, 96, &stats) == 0 && stats.beacons == 1);
	beacon[32] = 37;
	assert(survey_event(beacon, 96, &stats) < 0 && stats.beacons == 1);
}

static void check_dms(void)
{
	u8 reply[34] = { 2, 1, 0, 0x5c, 0, 17, 0, 2, 4, 0, 0, 0, 0, 0,
			 0x10, 7, 0, 6, 2, 1, 2, 3, 4, 5 };
	u8 mac[6], req[16];
	u32 i;

	assert(sizeof(dms_get_wlan) == 14 && dms_get_wlan[3] == 0x5c);
	assert(dms_wlan_addr(reply, 24, mac) && !memcmp(mac, reply + 18, 6));
	wlfw_mac_request(req, 0x321, mac);
	assert(get16(req + 1) == 0x321 && get16(req + 3) == 0x33 && get16(req + 5) == 9);
	assert(req[7] == 0x10 && get16(req + 8) == 6 && !memcmp(req + 10, mac, 6));
	for (i = 0; i < 24; i++)
		assert(!dms_wlan_addr(reply, i, mac));
	memcpy(reply + 24, reply + 14, 10);
	reply[5] = 27;
	assert(!dms_wlan_addr(reply, 34, mac));
	reply[5] = 17;
	for (i = 0; i < 19; i++) {
		reply[i] ^= 1;
		assert(!dms_wlan_addr(reply, 24, mac));
		reply[i] ^= 1;
	}
	memset(reply + 18, 0, 6);
	assert(!dms_wlan_addr(reply, 24, mac));
	assert(mac[0] == 2 && mac[5] == 5);
}

static void check_htc(void)
{
	u8 ready[20] = {0, 0, 12, 0, 0, 0, 0, 0, 1, 0, 3, 0, 0, 4, 9, 0};
	u8 conn[16] = {0, 0, 8, 0, 0, 0, 0, 0, 3, 0, 0, 1, 0, 1, 0, 4};

	u8 avail[56] = {1, 0, 48, 0, 0, 3, 0, 0, 3, 0, 0, 0, 20, 0, 0x2f, 2};
	u8 service[120] = {1, 0, 112, 0, 0, 0, 0, 0, 1, 0, 0, 0, 104, 0, 32, 0};

	u8 radio[52] = {1, 0, 44, 0, 0, 0, 0, 0, 2, 0, 0, 0, 36, 0, 35, 0};
	u8 credit[16] = {1, 2, 8, 0, 8, 0, 0, 0, 1, 4, 0, 0, 1, 1, 0, 0};

	u8 extended[448] = {1, 0, 184, 1, 0, 0, 0, 0, 9, 64, 0, 0, 76, 0, 172, 1};

	u8 device[72] = {1, 0, 64, 0, 0, 0, 0, 0, 34, 64, 0, 0, 56, 0, 52, 3};

	u8 notify[156] = {1, 0, 148, 0, 0, 0, 0, 0, 1, 160, 3, 0, 56, 0, 97, 2};

	notify[72] = 80;
	notify[74] = 18;
	assert(htc_wmi_event(notify, 156, 1) == 0);
	notify[72] = 84;
	assert(htc_wmi_event(notify, 156, 1) < 0);
	assert(htc_wmi_event(device, 72, 1) == 4);
	device[14] = 51;
	assert(htc_wmi_event(device, 72, 1) < 0);
	extended[92] = 96;
	extended[93] = 1;
	extended[94] = 18;
	assert(htc_wmi_event(extended, 448, 1) == 4);
	extended[8] = 8;
	assert(htc_wmi_event(extended, 448, 1) < 0);
	assert(sizeof(wmi_init) == 228 && get16(wmi_init + 2) == 220);
	assert(wmi_init[0] == 1 && wmi_init[8] == 1 && get16(wmi_init + 14) == 74);
	assert(htc_credit_only(credit, 16, 1));
	assert(!htc_credit_only(credit, 15, 1));
	credit[0] = 0;
	assert(htc_credit_only(credit, 16, 1));
	credit[12] = 2;
	assert(!htc_credit_only(credit, 16, 1));
	credit[0] = credit[12] = 1;
	assert(htc_wmi_event(radio, 52, 1) == 2);
	radio[12] = 32;
	assert(htc_wmi_event(radio, 52, 1) < 0);
	avail[36] = 16;
	avail[38] = 16;
	assert(htc_wmi_event(avail, 56, 1) == 3);
	assert(htc_wmi_event(avail, 56, 2) < 0);
	avail[36] = 20;
	assert(htc_wmi_event(avail, 56, 1) < 0);
	assert(htc_wmi_event(service, 120, 1) == 1);
	for (u32 n = 0; n < 120; n++)
		assert(htc_wmi_event(service, n, 1) < 0);
	service[9] = 0x10;
	assert(htc_wmi_event(service, 120, 1) < 0);
	service[9] = 0;
	service[1] = 2;
	service[4] = 120;
	assert(htc_wmi_event(service, 120, 1) < 0);

	assert(htc_peer_ring(0x88745580, 0x10, 64, 64));
	assert(htc_peer_ring(0x88748500, 0x30, 32, 32));
	assert(!htc_peer_ring(0x88745580, 0x11, 64, 64));
	assert(!htc_peer_ring(0x88745581, 0, 64, 64));
	assert(!htc_peer_ring(0x888fffe0, 0, 64, 64));
	assert(!htc_peer_ring(0x88745580, 0, 32, 64));
	assert(sizeof(htc_wmi) == 16 && sizeof(htc_htt) == 16 && sizeof(htc_setup) == 20);
	assert(get16(htc_wmi + 10) == 0x100 && get16(htc_wmi + 12) == 0x100);
	assert(get16(htc_htt + 10) == 0x300 && get16(htc_htt + 12) == 8);
	assert(htc_wmi[5] == 0 && htc_htt[5] == 1 && htc_setup[5] == 2 && htc_setup[8] == 5);
	assert(htc_control(ready, 20, 0, 0, 0));
	for (u32 n = 0; n < 20; n++)
		assert(!htc_control(ready, n, 0, 0, 0));
	ready[2] = 8;
	assert(htc_control(ready, 16, 0, 0, 0));
	ready[13] = 0;
	assert(!htc_control(ready, 16, 0, 0, 0));
	assert(htc_control(conn, 16, 0x100, 9, 0));
	assert(!htc_control(conn, 16, 0x300, 9, 0));
	assert(!htc_control(conn, 16, 0x100, 1, 0));
	assert(!htc_control(conn, 16, 0x100, 9, 1));
	conn[12] = 1;
	assert(!htc_control(conn, 16, 0x100, 9, 0));
	conn[12] = 0;
	conn[1] = 2;
	assert(!htc_control(conn, 16, 0x100, 9, 0));
}

int main(void)
{
	u8 rsp[] = { 2, 11, 0, 0x23, 0, 7, 0, 2, 4, 0, 0, 0, 0, 0 };
	u8 ready[] = { 4, 3, 0, 0x21, 0, 0, 0 };
	u8 extra[21];
	unsigned int i;

	assert(sizeof(wlfw_cfg) == 574 && sizeof(wlfw_mode) == 18);
	assert(get16(wlfw_cfg + 3) == wlfw_expected(8));
	assert(get16(wlfw_cfg + 5) == sizeof(wlfw_cfg) - 7);
	assert(wlfw_cfg[22] == 0x11 && wlfw_cfg[25] == 12);
	assert(wlfw_cfg[266] == 0x12 && wlfw_cfg[269] == 21);
	assert(wlfw_cfg[522] == 0x13 && wlfw_cfg[525] == 12);
	assert(get16(wlfw_mode + 3) == wlfw_expected(10));
	assert(get16(wlfw_mode + 5) == sizeof(wlfw_mode) - 7);
	assert(!memcmp(wlfw_mode + 7, (u8[]){1,4,0,0,0,0,0,0x10,1,0,0}, 11));
	assert(wlfw_ready(ready, sizeof(ready), 6));
	assert(wlfw_ready(ready, sizeof(ready), 7));
	assert(!wlfw_ready(ready, sizeof(ready), 5));
	assert(!wlfw_ready(ready, sizeof(ready), 8));
	assert(!wlfw_ready(ready, sizeof(ready) - 1, 7));
	assert(wlfw_ack(rsp, sizeof(rsp), 11, wlfw_expected(8)));
	assert(!wlfw_ack(rsp, sizeof(rsp), 12, wlfw_expected(8)));
	assert(!wlfw_ack(rsp, sizeof(rsp), 11, wlfw_expected(10)));
	for (i = 0; i < sizeof(rsp); i++) {
		assert(!wlfw_ack(rsp, i, 11, 0x23));
		rsp[i] ^= 1;
		assert(!wlfw_ack(rsp, sizeof(rsp), 11, 0x23));
		rsp[i] ^= 1;
	}
	memcpy(extra, rsp, sizeof(rsp));
	memcpy(extra + sizeof(rsp), rsp + 7, 7);
	extra[5] = 14;
	assert(!wlfw_ack(extra, sizeof(extra), 11, 0x23));
	extra[7] = 0x10;
	assert(wlfw_ack(extra, sizeof(extra), 11, 0x23));
	extra[15] = 5;
	assert(!wlfw_ack(extra, sizeof(extra), 11, 0x23));
	assert(!wlfw_expected(7) && !wlfw_expected(9) && !wlfw_expected(11));
	check_dms();
	check_htc();
	check_survey();
	check_survey_bss();
	check_storage();
	puts("JR510 HTC and WLFW request layouts, READY ordering and response checks passed");
	return 0;
}
