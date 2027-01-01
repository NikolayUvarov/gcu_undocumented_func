//! The AIC8800's LMAC messages over SDIO (205-DRV-0141), RivieraWaves' kernel messages: a request is a record header
//! (length, type 0x11, CRC-8), a zero word, then id, destination task, source task (the driver's, 100) and parameter
//! length, each 16 bits little-endian, then the parameters; the firmware's message (E2A) is id, two task ids, parameter
//! length, a pattern word, then the parameters. A request names the confirm it waits for; everything else (indications,
//! a stale confirm, data) is handed on. The ids are each task's first message (task << 10) counted in the order of
//! lmac_msg.h and aic_bsp_driver.h; the parameter layouts are those headers' structures as C lays them out (natural
//! alignment, little-endian). Read from orangepi-xunlong/linux-orangepi 3de7a14a (aic8800_bsp, aic8800_fdrv) for the
//! interface only; no code taken.
use crate::bus::{self, Bad, Error, Record, Sdio};

/// Kernel tasks, and the driver's own id.
pub const TASK_MM: u16 = 0;
pub const TASK_DBG: u16 = 1;
pub const TASK_SCANU: u16 = 4;
pub const TASK_ME: u16 = 5;
pub const TASK_SM: u16 = 6;
pub const DRV_TASK: u16 = 100;

pub const fn id(task: u16, index: u16) -> u16 { task << 10 | index }
pub const fn task(id: u16) -> u16 { id >> 10 }

// MM.
pub const MM_RESET_REQ: u16 = id(TASK_MM, 0);
pub const MM_RESET_CFM: u16 = id(TASK_MM, 1);
pub const MM_START_REQ: u16 = id(TASK_MM, 2);
pub const MM_START_CFM: u16 = id(TASK_MM, 3);
pub const MM_VERSION_REQ: u16 = id(TASK_MM, 4);
pub const MM_VERSION_CFM: u16 = id(TASK_MM, 5);
pub const MM_ADD_IF_REQ: u16 = id(TASK_MM, 6);
pub const MM_ADD_IF_CFM: u16 = id(TASK_MM, 7);
pub const MM_KEY_ADD_REQ: u16 = id(TASK_MM, 36);
pub const MM_KEY_ADD_CFM: u16 = id(TASK_MM, 37);
pub const MM_KEY_DEL_REQ: u16 = id(TASK_MM, 38);
pub const MM_KEY_DEL_CFM: u16 = id(TASK_MM, 39);
pub const MM_CONNECTION_LOSS_IND: u16 = id(TASK_MM, 67);
pub const MM_SET_COEX_REQ: u16 = id(TASK_MM, 101);
pub const MM_SET_COEX_CFM: u16 = id(TASK_MM, 102);
pub const MM_SET_RF_CONFIG_REQ: u16 = id(TASK_MM, 103);
pub const MM_SET_RF_CONFIG_CFM: u16 = id(TASK_MM, 104);
pub const MM_SET_RF_CALIB_REQ: u16 = id(TASK_MM, 105);
pub const MM_SET_RF_CALIB_CFM: u16 = id(TASK_MM, 106);
pub const MM_GET_MAC_ADDR_REQ: u16 = id(TASK_MM, 115);
pub const MM_GET_MAC_ADDR_CFM: u16 = id(TASK_MM, 116);
pub const MM_SET_TXPWR_IDX_LVL_REQ: u16 = id(TASK_MM, 119);
pub const MM_SET_TXPWR_IDX_LVL_CFM: u16 = id(TASK_MM, 120);
pub const MM_SET_TXPWR_OFST_REQ: u16 = id(TASK_MM, 121);
pub const MM_SET_TXPWR_OFST_CFM: u16 = id(TASK_MM, 122);
pub const MM_SET_STACK_START_REQ: u16 = id(TASK_MM, 123);
pub const MM_SET_STACK_START_CFM: u16 = id(TASK_MM, 124);
pub const MM_GET_FW_VERSION_REQ: u16 = id(TASK_MM, 128);
pub const MM_GET_FW_VERSION_CFM: u16 = id(TASK_MM, 129);
pub const MM_SET_TXPWR_LVL_ADJ_REQ: u16 = id(TASK_MM, 137);
pub const MM_SET_TXPWR_LVL_ADJ_CFM: u16 = id(TASK_MM, 138);
// DBG (the BSP's list, whose binding messages follow the RF test pair).
pub const DBG_MEM_READ_REQ: u16 = id(TASK_DBG, 0);
pub const DBG_MEM_READ_CFM: u16 = id(TASK_DBG, 1);
pub const DBG_MEM_WRITE_REQ: u16 = id(TASK_DBG, 2);
pub const DBG_MEM_WRITE_CFM: u16 = id(TASK_DBG, 3);
pub const DBG_ERROR_IND: u16 = id(TASK_DBG, 8);
pub const DBG_MEM_BLOCK_WRITE_REQ: u16 = id(TASK_DBG, 11);
pub const DBG_MEM_BLOCK_WRITE_CFM: u16 = id(TASK_DBG, 12);
pub const DBG_START_APP_REQ: u16 = id(TASK_DBG, 13);
pub const DBG_START_APP_CFM: u16 = id(TASK_DBG, 14);
pub const DBG_MEM_MASK_WRITE_REQ: u16 = id(TASK_DBG, 17);
pub const DBG_MEM_MASK_WRITE_CFM: u16 = id(TASK_DBG, 18);
pub const DBG_BINDING_REQ: u16 = id(TASK_DBG, 21);
pub const DBG_BINDING_CFM: u16 = id(TASK_DBG, 22);
pub const DBG_BINDING_IND: u16 = id(TASK_DBG, 23);
// SCANU.
pub const SCANU_START_REQ: u16 = id(TASK_SCANU, 0);
/// One channel's survey during a scan (an indication; lmac_msg.h's MM index 79).
pub const MM_CHANNEL_SURVEY_IND: u16 = id(TASK_MM, 79);
/// The scan's end (an indication: Linux waits for SCANU_START_CFM_ADDTIONAL as the request's confirm).
pub const SCANU_START_CFM: u16 = id(TASK_SCANU, 1);
pub const SCANU_RESULT_IND: u16 = id(TASK_SCANU, 4);
pub const SCANU_START_CFM_ADDTIONAL: u16 = id(TASK_SCANU, 9);
pub const SCANU_CANCEL_REQ: u16 = id(TASK_SCANU, 10);
pub const SCANU_CANCEL_CFM: u16 = id(TASK_SCANU, 11);
// ME.
pub const ME_CONFIG_REQ: u16 = id(TASK_ME, 0);
pub const ME_CONFIG_CFM: u16 = id(TASK_ME, 1);
pub const ME_CHAN_CONFIG_REQ: u16 = id(TASK_ME, 2);
pub const ME_CHAN_CONFIG_CFM: u16 = id(TASK_ME, 3);
pub const ME_SET_CONTROL_PORT_REQ: u16 = id(TASK_ME, 4);
pub const ME_SET_CONTROL_PORT_CFM: u16 = id(TASK_ME, 5);
pub const ME_TKIP_MIC_FAILURE_IND: u16 = id(TASK_ME, 6);
pub const ME_TX_CREDITS_UPDATE_IND: u16 = id(TASK_ME, 11);
// SM.
pub const SM_CONNECT_REQ: u16 = id(TASK_SM, 0);
pub const SM_CONNECT_CFM: u16 = id(TASK_SM, 1);
pub const SM_CONNECT_IND: u16 = id(TASK_SM, 2);
pub const SM_DISCONNECT_REQ: u16 = id(TASK_SM, 3);
pub const SM_DISCONNECT_CFM: u16 = id(TASK_SM, 4);
pub const SM_DISCONNECT_IND: u16 = id(TASK_SM, 5);
pub const SM_EXTERNAL_AUTH_REQUIRED_IND: u16 = id(TASK_SM, 6);

/// The confirm a request waits for.
pub fn confirm_of(request: u16) -> Option<u16> {
    Some(match request {
        SCANU_START_REQ => SCANU_START_CFM_ADDTIONAL,
        MM_RESET_REQ | MM_START_REQ | MM_VERSION_REQ | MM_ADD_IF_REQ | MM_KEY_ADD_REQ | MM_KEY_DEL_REQ | MM_SET_COEX_REQ
        | MM_SET_RF_CONFIG_REQ | MM_SET_RF_CALIB_REQ | MM_GET_MAC_ADDR_REQ | MM_SET_TXPWR_IDX_LVL_REQ
        | MM_SET_TXPWR_OFST_REQ | MM_SET_STACK_START_REQ | MM_GET_FW_VERSION_REQ | MM_SET_TXPWR_LVL_ADJ_REQ
        | DBG_MEM_READ_REQ | DBG_MEM_WRITE_REQ | DBG_MEM_BLOCK_WRITE_REQ | DBG_START_APP_REQ | DBG_MEM_MASK_WRITE_REQ
        | DBG_BINDING_REQ | SCANU_CANCEL_REQ | ME_CONFIG_REQ | ME_CHAN_CONFIG_REQ | ME_SET_CONTROL_PORT_REQ
        | SM_CONNECT_REQ | SM_DISCONNECT_REQ => request + 1,
        _ => return None,
    })
}

/// A request's bytes before its parameters: record header, zero word, message header.
pub const A2E_HEADER: usize = 16;
/// A firmware message's bytes before its parameters.
pub const E2A_HEADER: usize = 12;
/// The driver's command buffer, padding included (Linux's CMD_BUF_MAX).
pub const TX_MAX: usize = 1536;
/// The most parameter bytes a firmware message carries (Linux's IPC_E2A_MSG_PARAM_SIZE words).
pub const E2A_PARAM_MAX: usize = 1024;

/// A request into `out`: its header and `param`; the bytes before padding. Refused when its padded frame passes TX_MAX.
pub fn request(out: &mut [u8], id: u16, param: &[u8]) -> Result<usize, Bad> {
    let length = A2E_HEADER + param.len();
    if bus::message_length(length) > TX_MAX || out.len() < length { return Err(Bad::Field("request length", length as u32)); }
    // The header's length counts what follows it: the zero word, the message header, the parameters.
    out[..4].copy_from_slice(&bus::record_header(length - bus::RECORD_HEADER, bus::TYPE_MESSAGE));
    out[4..8].fill(0);
    out[8..10].copy_from_slice(&id.to_le_bytes());
    out[10..12].copy_from_slice(&task(id).to_le_bytes());
    out[12..14].copy_from_slice(&DRV_TASK.to_le_bytes());
    out[14..16].copy_from_slice(&(param.len() as u16).to_le_bytes());
    out[A2E_HEADER..length].copy_from_slice(param);
    Ok(length)
}

/// A firmware message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message<'a> { pub id: u16, pub dest: u16, pub src: u16, pub pattern: u32, pub param: &'a [u8] }

/// The message in a Message record's bytes; its parameter length bounded by the record and E2A_PARAM_MAX.
pub fn message(bytes: &[u8]) -> Result<Message<'_>, Bad> {
    if bytes.len() < E2A_HEADER { return Err(Bad::Short(bytes.len(), E2A_HEADER)); }
    let length = u16_at(bytes, 6) as usize;
    if length > E2A_PARAM_MAX || E2A_HEADER + length > bytes.len() { return Err(Bad::Short(bytes.len(), E2A_HEADER + length)); }
    Ok(Message { id: u16_at(bytes, 0), dest: u16_at(bytes, 2), src: u16_at(bytes, 4), pattern: u32_at(bytes, 8), param: &bytes[E2A_HEADER..E2A_HEADER + length] })
}

pub fn u16_at(bytes: &[u8], at: usize) -> u16 { u16::from_le_bytes([bytes[at], bytes[at + 1]]) }
pub fn u32_at(bytes: &[u8], at: usize) -> u32 { u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) }
fn put16(out: &mut [u8], at: usize, value: u16) { out[at..at + 2].copy_from_slice(&value.to_le_bytes()); }
fn put32(out: &mut [u8], at: usize, value: u32) { out[at..at + 4].copy_from_slice(&value.to_le_bytes()); }
fn need(param: &[u8], size: usize) -> Result<(), Bad> { if param.len() < size { Err(Bad::Param(param.len(), size)) } else { Ok(()) } }

// DBG requests.
pub fn mem_read(address: u32) -> [u8; 4] { address.to_le_bytes() }
pub fn mem_write(address: u32, value: u32) -> [u8; 8] {
    let mut out = [0u8; 8];
    put32(&mut out, 0, address);
    put32(&mut out, 4, value);
    out
}
pub fn mem_mask_write(address: u32, mask: u32, value: u32) -> [u8; 12] {
    let mut out = [0u8; 12];
    put32(&mut out, 0, address);
    put32(&mut out, 4, mask);
    put32(&mut out, 8, value);
    out
}
/// The most bytes one block write carries.
pub const BLOCK_WRITE_MAX: usize = 1024;
/// A block write's parameters are always the whole structure: address, size, 1024 bytes of data zero-filled.
pub const BLOCK_WRITE_PARAM: usize = 8 + BLOCK_WRITE_MAX;
pub fn mem_block_write(address: u32, chunk: &[u8]) -> Result<[u8; BLOCK_WRITE_PARAM], Bad> {
    if chunk.is_empty() || chunk.len() > BLOCK_WRITE_MAX { return Err(Bad::Field("block write size", chunk.len() as u32)); }
    let mut out = [0u8; BLOCK_WRITE_PARAM];
    put32(&mut out, 0, address);
    put32(&mut out, 4, chunk.len() as u32);
    out[8..8 + chunk.len()].copy_from_slice(chunk);
    Ok(out)
}
/// HOST_START_APP_AUTO: the boot ROM jumps to the address.
pub const START_APP_AUTO: u32 = 1;
pub fn start_app(address: u32, kind: u32) -> [u8; 8] { mem_write(address, kind) }
pub fn binding(data: &[u8; 16]) -> [u8; 16] { *data }

// DBG confirms.
/// DBG_MEM_READ_CFM: the address and the word there.
pub fn mem_read_cfm(param: &[u8]) -> Result<(u32, u32), Bad> { need(param, 8)?; Ok((u32_at(param, 0), u32_at(param, 4))) }
/// DBG_START_APP_CFM: the boot status (its low byte is aicbsp's hwinfo_r).
pub fn start_app_cfm(param: &[u8]) -> Result<u32, Bad> { need(param, 4)?; Ok(u32_at(param, 0)) }
/// A confirm whose first byte is its status (binding, SM_CONNECT_CFM).
pub fn status_cfm(param: &[u8]) -> Result<u8, Bad> { need(param, 1)?; Ok(param[0]) }
/// DBG_BINDING_IND's 16 bytes.
pub fn binding_ind(param: &[u8]) -> Result<[u8; 16], Bad> { need(param, 16)?; Ok(param[..16].try_into().unwrap()) }

// MM requests.
/// MM_SET_STACK_START_REQ: on, efuse valid, vendor info (the D80: bit 5), firmware trace to the host.
pub fn stack_start(on: bool, efuse_valid: bool, vendor_info: u8, trace: bool) -> [u8; 4] { [on as u8, efuse_valid as u8, vendor_info, trace as u8] }
pub const STACK_VENDOR_D80: u8 = 1 << 5;
/// MM_GET_FW_VERSION_REQ carries one zero byte.
pub fn fw_version() -> [u8; 1] { [0] }
pub fn mac_addr() -> [u8; 4] { 1u32.to_le_bytes() }
/// MM_START_REQ: the PHY configuration (zero), the U-APSD timeout, the LP clock's accuracy in ppm.
pub const START_PARAM: usize = 72;
pub fn start(uapsd_timeout: u32, lp_clk_ppm: u16) -> [u8; START_PARAM] {
    let mut out = [0u8; START_PARAM];
    put32(&mut out, 64, uapsd_timeout);
    put16(&mut out, 68, lp_clk_ppm);
    out
}
/// Interface types of MM_ADD_IF_REQ.
pub const IF_STA: u8 = 0;
pub const IF_AP: u8 = 2;
pub const IF_MONITOR: u8 = 4;
pub fn add_if(kind: u8, mac: [u8; 6], p2p: bool) -> [u8; 10] {
    let mut out = [0u8; 10];
    out[0] = kind;
    out[2..8].copy_from_slice(&mac);
    out[8] = p2p as u8;
    out
}
/// MM_SET_COEX_REQ: Bluetooth on, no coexistence null, its null CTS (as Linux at a station's start).
pub fn coex(disable_coexnull: bool, enable_nullcts: bool) -> [u8; 16] {
    let mut out = [0u8; 16];
    out[0] = 1;
    out[1] = disable_coexnull as u8;
    out[2] = enable_nullcts as u8;
    out
}

/// TX power levels in dBm per rate (txpwr_lvl_conf_v3_t), sent with MM_SET_TXPWR_IDX_LVL_REQ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TxPower {
    pub enable: bool,
    pub b_ag_2g4: [i8; 12],
    pub n_ac_2g4: [i8; 10],
    pub ax_2g4: [i8; 12],
    pub a_5g: [i8; 12],
    pub n_ac_5g: [i8; 10],
    pub ax_5g: [i8; 12],
}
pub const TXPWR_PARAM: usize = 69;
impl TxPower {
    /// aic8800_fdrv's built-in levels, used when aic_userconfig_8800d80.txt changes none (-128 for 5 GHz's CCK slots).
    pub const DEFAULT: TxPower = TxPower {
        enable: true,
        b_ag_2g4: [20, 20, 20, 20, 20, 20, 20, 20, 18, 18, 16, 16],
        n_ac_2g4: [20, 20, 20, 20, 18, 18, 16, 16, 16, 16],
        ax_2g4: [20, 20, 20, 20, 18, 18, 16, 16, 16, 16, 15, 15],
        a_5g: [-128, -128, -128, -128, 20, 20, 20, 20, 18, 18, 16, 16],
        n_ac_5g: [20, 20, 20, 20, 18, 18, 16, 16, 16, 15],
        ax_5g: [20, 20, 20, 20, 18, 18, 16, 16, 16, 15, 14, 14],
    };
    pub fn encode(&self) -> [u8; TXPWR_PARAM] {
        let mut out = [0u8; TXPWR_PARAM];
        out[0] = self.enable as u8;
        let mut at = 1;
        for list in [&self.b_ag_2g4[..], &self.n_ac_2g4, &self.ax_2g4, &self.a_5g, &self.n_ac_5g, &self.ax_5g] {
            for &level in list { out[at] = level as u8; at += 1; }
        }
        out
    }
}

/// MM_SET_RF_CALIB_REQ as Linux fills it for the D80, and its xtal trims (0 unless the user configuration sets them).
pub const RF_CALIB_PARAM: usize = 24;
pub fn rf_calib(xtal_cap: u8, xtal_cap_fine: u8) -> [u8; RF_CALIB_PARAM] {
    let mut out = [0u8; RF_CALIB_PARAM];
    put32(&mut out, 0, 0x0F8F);
    put32(&mut out, 4, 0x0F0F);
    put32(&mut out, 8, 0x0C34_C008);
    put32(&mut out, 12, 0);
    put32(&mut out, 16, 0x0026_4203);
    out[20] = xtal_cap;
    out[21] = xtal_cap_fine;
    out
}

/// Ciphers of MM_KEY_ADD_REQ (mac_cipher_suite).
pub const CIPHER_WEP40: u8 = 0;
pub const CIPHER_TKIP: u8 = 1;
pub const CIPHER_CCMP: u8 = 2;
pub const CIPHER_WEP104: u8 = 3;
pub const CIPHER_BIP_CMAC_128: u8 = 5;
pub const KEY_MAX: usize = 32;
/// MM_KEY_ADD_REQ: a pairwise key for `sta`, or a group key at `index` (sta 0xFF), of `vif`.
pub fn key_add(vif: u8, sta: u8, pairwise: bool, index: u8, cipher: u8, key: &[u8]) -> Result<[u8; 44], Bad> {
    if key.is_empty() || key.len() > KEY_MAX { return Err(Bad::Field("key length", key.len() as u32)); }
    let mut out = [0u8; 44];
    out[0] = if sta == 0xFF { index } else { 0 };
    out[1] = sta;
    out[4] = key.len() as u8;
    out[8..8 + key.len()].copy_from_slice(key);
    out[40] = cipher;
    out[41] = vif;
    out[43] = pairwise as u8;
    Ok(out)
}

// MM confirms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version { pub lmac: u32, pub machw_1: u32, pub machw_2: u32, pub phy_1: u32, pub phy_2: u32, pub features: u32, pub max_sta: u16, pub max_vif: u8 }
pub fn version_cfm(param: &[u8]) -> Result<Version, Bad> {
    need(param, 27)?;
    Ok(Version {
        lmac: u32_at(param, 0), machw_1: u32_at(param, 4), machw_2: u32_at(param, 8), phy_1: u32_at(param, 12),
        phy_2: u32_at(param, 16), features: u32_at(param, 20), max_sta: u16_at(param, 24), max_vif: param[26],
    })
}
/// MM_SET_STACK_START_CFM: 5 GHz supported, the vendor info.
pub fn stack_start_cfm(param: &[u8]) -> Result<(bool, u8), Bad> { need(param, 2)?; Ok((param[0] != 0, param[1])) }
/// MM_GET_FW_VERSION_CFM: the version's text, its length bounded by its 63 bytes.
pub fn fw_version_cfm(param: &[u8]) -> Result<&[u8], Bad> {
    need(param, 1)?;
    let length = param[0] as usize;
    if length > 63 { return Err(Bad::Field("firmware version length", length as u32)); }
    need(param, 1 + length)?;
    Ok(&param[1..1 + length])
}
pub fn mac_addr_cfm(param: &[u8]) -> Result<[u8; 6], Bad> { need(param, 6)?; Ok(param[..6].try_into().unwrap()) }
/// MM_ADD_IF_CFM: status, the interface's index.
pub fn add_if_cfm(param: &[u8]) -> Result<(u8, u8), Bad> { need(param, 2)?; Ok((param[0], param[1])) }
/// MM_KEY_ADD_CFM: status, the hardware key index.
pub fn key_add_cfm(param: &[u8]) -> Result<(u8, u8), Bad> { need(param, 2)?; Ok((param[0], param[1])) }
/// MM_SET_RF_CALIB_CFM: the RX and TX gain tables' addresses (2.4 then 5 GHz).
pub fn rf_calib_cfm(param: &[u8]) -> Result<[u32; 4], Bad> { need(param, 16)?; Ok(core::array::from_fn(|k| u32_at(param, 4 * k))) }

/// A channel as the firmware takes it (mac_chan_def): MHz, band (0: 2.4 GHz, 1: 5 GHz), flags, the most dBm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Channel { pub freq: u16, pub band: u8, pub flags: u8, pub tx_power: i8 }
/// mac_chan_flags.
pub const CHAN_NO_IR: u8 = 1 << 0;
pub const CHAN_DISABLED: u8 = 1 << 1;
pub const CHAN_RADAR: u8 = 1 << 2;
pub const BAND_2G4: u8 = 0;
pub const BAND_5G: u8 = 1;
pub const CHANNEL_BYTES: usize = 6;
impl Channel {
    pub fn put(&self, out: &mut [u8]) {
        put16(out, 0, self.freq);
        out[2] = self.band;
        out[3] = self.flags;
        out[4] = self.tx_power as u8;
        out[5] = 0;
    }
    pub fn get(bytes: &[u8]) -> Channel { Channel { freq: u16_at(bytes, 0), band: bytes[2], flags: bytes[3], tx_power: bytes[4] as i8 } }
    /// The 802.11 channel number of its frequency (0 when none).
    pub fn number(&self) -> u8 { number(self.freq) }
}
/// The channel number of `freq` MHz: 2.4 GHz 1 to 14, 5 GHz from 5000 MHz.
pub fn number(freq: u16) -> u8 {
    match freq {
        2484 => 14,
        2412..=2472 if (freq - 2407) % 5 == 0 => ((freq - 2407) / 5) as u8,
        5000..=5895 if freq % 5 == 0 => ((freq - 5000) / 5) as u8,
        _ => 0,
    }
}
/// The frequency of channel `number` (2.4 GHz for 1 to 14, else 5 GHz).
pub fn frequency(number: u8) -> u16 {
    match number { 14 => 2484, 1..=13 => 2407 + 5 * number as u16, _ => 5000 + 5 * number as u16 }
}

/// ME_CHAN_CONFIG_REQ: the channels the firmware may use, at most 14 at 2.4 GHz and 28 at 5 GHz.
pub const CHAN_CONFIG_PARAM: usize = 254;
pub const CHANNELS_2G4_MAX: usize = 14;
pub const CHANNELS_5G_MAX: usize = 28;
pub fn chan_config(two: &[Channel], five: &[Channel]) -> Result<[u8; CHAN_CONFIG_PARAM], Bad> {
    if two.len() > CHANNELS_2G4_MAX { return Err(Bad::Field("2.4 GHz channels", two.len() as u32)); }
    if five.len() > CHANNELS_5G_MAX { return Err(Bad::Field("5 GHz channels", five.len() as u32)); }
    let mut out = [0u8; CHAN_CONFIG_PARAM];
    for (k, channel) in two.iter().enumerate() { channel.put(&mut out[CHANNEL_BYTES * k..]); }
    for (k, channel) in five.iter().enumerate() { channel.put(&mut out[84 + CHANNEL_BYTES * k..]); }
    out[252] = two.len() as u8;
    out[253] = five.len() as u8;
    Ok(out)
}

/// ME_CONFIG_REQ: the station's capabilities and the firmware's behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeConfig {
    pub ht: bool,
    pub ht_capa_info: u16,
    pub a_mpdu_param: u8,
    pub mcs: [u8; 16],
    pub vht: bool,
    pub vht_capa_info: u32,
    pub vht_rx_mcs_map: u16,
    pub vht_tx_mcs_map: u16,
    /// The highest rate of a VHT stream, Mbit/s, both ways.
    pub vht_highest: u16,
    pub he: Option<He>,
    /// Frames' lifetime in the firmware, ms.
    pub tx_lifetime: u16,
    /// 0: 20 MHz, 1: 40, 2: 80.
    pub bw_max: u8,
    pub power_save: bool,
    pub antenna_diversity: bool,
    pub dynamic_power_save: bool,
}
/// The HE part: MAC and PHY capabilities, the MCS map up to 80 MHz (both ways), the PPE thresholds' first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct He { pub mac: [u8; 6], pub phy: [u8; 11], pub mcs_map: u16, pub ppe: [u8; 4] }
pub const ME_CONFIG_PARAM: usize = 112;
/// HT capability bits.
pub const HT_LDPC: u16 = 1 << 0;
pub const HT_40: u16 = 1 << 1;
pub const HT_SGI_40: u16 = 1 << 6;
pub const HT_RX_STBC: u16 = 1 << 8;
/// VHT capability bits: LDPC, the short guard interval at 80 MHz, STBC of one stream, beamformee (four streams sounded), MU beamformee,
/// A-MPDUs up to 1 MiB; an MPDU of at most 3895 bytes, since a longer one would not be held for its turn (reorder.rs).
pub const VHT_ONE_STREAM: u32 = 1 << 4 | 1 << 5 | 1 << 8 | 1 << 12 | 3 << 13 | 1 << 20 | 7 << 23;
pub const HT_SGI_20: u16 = 1 << 5;
impl MeConfig {
    /// One stream, HT at 20 MHz (MCS 0 to 7, short guard interval), no VHT or HE, power save off: a first, plain set.
    pub const PLAIN: MeConfig = MeConfig {
        ht: true, ht_capa_info: HT_LDPC | HT_SGI_20, a_mpdu_param: 0x03,
        mcs: [0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        vht: false, vht_capa_info: 0, vht_rx_mcs_map: 0xFFFF, vht_tx_mcs_map: 0xFFFF, vht_highest: 0, he: None,
        tx_lifetime: 1000, bw_max: 0, power_save: false, antenna_diversity: true, dynamic_power_save: false,
    };
    /// One stream of HT, VHT and HE, up to 80 MHz: what the vendor's driver announces for the D80, but for A-MSDUs over 3839 bytes and
    /// a beamformer for several stations, which it says and this station is not. The firmware picks the width of each association.
    pub const WIDE: MeConfig = MeConfig {
        ht: true, ht_capa_info: HT_LDPC | HT_40 | HT_SGI_20 | HT_SGI_40 | HT_RX_STBC, a_mpdu_param: 0x1F,
        // MCS 0 to 7 and 32, at most 150 Mbit/s, the transmit set the same.
        mcs: [0xFF, 0, 0, 0, 0x01, 0, 0, 0, 0, 0, 150, 0, 0x01, 0, 0, 0],
        vht: true, vht_capa_info: VHT_ONE_STREAM, vht_rx_mcs_map: 0xFFFE, vht_tx_mcs_map: 0xFFFE, vht_highest: 390,
        he: Some(He { mac: [0, 0, 2, 0, 0, 0], phy: [0x06, 0xE0, 0x2B, 0x58, 0x0D, 0xC0, 0xCF, 0x04, 0x02, 0x30, 0x00], mcs_map: 0xFFFE, ppe: [0x38, 0x1C, 0xC7, 0x07] }),
        tx_lifetime: 1000, bw_max: 2, power_save: false, antenna_diversity: true, dynamic_power_save: false,
    };
    pub fn encode(&self) -> [u8; ME_CONFIG_PARAM] {
        let mut out = [0u8; ME_CONFIG_PARAM];
        put16(&mut out, 0, self.ht_capa_info);
        out[2] = self.a_mpdu_param;
        out[3..19].copy_from_slice(&self.mcs);
        if self.vht {
            put32(&mut out, 32, self.vht_capa_info);
            put16(&mut out, 36, self.vht_rx_mcs_map);
            put16(&mut out, 38, self.vht_highest);
            put16(&mut out, 40, self.vht_tx_mcs_map);
            put16(&mut out, 42, self.vht_highest);
        }
        if let Some(he) = &self.he {
            out[44..50].copy_from_slice(&he.mac);
            out[50..61].copy_from_slice(&he.phy);
            put16(&mut out, 62, he.mcs_map);
            put16(&mut out, 64, he.mcs_map);
            // 160 and 80+80 MHz: no stream.
            out[66..74].fill(0xFF);
            out[74..78].copy_from_slice(&he.ppe);
        }
        put16(&mut out, 100, self.tx_lifetime);
        out[102] = self.bw_max;
        out[103] = self.ht as u8;
        out[104] = self.vht as u8;
        out[105] = self.he.is_some() as u8;
        out[107] = self.power_save as u8;
        out[108] = self.antenna_diversity as u8;
        out[109] = self.dynamic_power_save as u8;
        out
    }
}

/// sm_connect_req's flags (mac_connection_flags).
pub const CONTROL_PORT_HOST: u32 = 1 << 0;
pub const CONTROL_PORT_NO_ENC: u32 = 1 << 1;
pub const DISABLE_HT: u32 = 1 << 2;
pub const WPA_WPA2_IN_USE: u32 = 1 << 3;
pub const MFP_IN_USE: u32 = 1 << 4;
pub const REASSOCIATION: u32 = 1 << 5;
pub const AUTH_OPEN: u8 = 0;
pub const ETHERTYPE_EAPOL: u16 = 0x888E;
pub const CONNECT_PARAM: usize = 320;
pub const CONNECT_IE_MAX: usize = 256;
/// SM_CONNECT_REQ: the SSID, the BSSID (broadcast: any), the channel (freq 0xFFFF: any), flags, the EAPOL ethertype
/// the host's control port takes, the association's extra elements (the station's RSN), interval, auth type, vif.
pub struct Connect<'a> { pub ssid: &'a [u8], pub bssid: [u8; 6], pub channel: Channel, pub flags: u32, pub ethertype: u16, pub ies: &'a [u8], pub listen_interval: u16, pub dont_wait_bcmc: bool, pub auth: u8, pub uapsd_queues: u8, pub vif: u8 }
pub fn connect(c: &Connect) -> Result<[u8; CONNECT_PARAM], Bad> {
    if c.ssid.len() > 32 { return Err(Bad::Field("SSID length", c.ssid.len() as u32)); }
    if c.ies.len() > CONNECT_IE_MAX { return Err(Bad::Field("connect elements", c.ies.len() as u32)); }
    let mut out = [0u8; CONNECT_PARAM];
    out[0] = c.ssid.len() as u8;
    out[1..1 + c.ssid.len()].copy_from_slice(c.ssid);
    out[34..40].copy_from_slice(&c.bssid);
    c.channel.put(&mut out[40..46]);
    put32(&mut out, 48, c.flags);
    // The control port's type as cfg80211 gives it, big-endian (rwnx_msg_tx.c copies its __be16 control_port_ethertype).
    out[52..54].copy_from_slice(&c.ethertype.to_be_bytes());
    put16(&mut out, 54, c.ies.len() as u16);
    put16(&mut out, 56, c.listen_interval);
    out[58] = c.dont_wait_bcmc as u8;
    out[59] = c.auth;
    out[60] = c.uapsd_queues;
    out[61] = c.vif;
    out[64..64 + c.ies.len()].copy_from_slice(c.ies);
    Ok(out)
}
/// MM_KEY_DEL_REQ: the firmware's key at `hw_key_idx` (MM_KEY_ADD_CFM's) removed.
pub fn key_del(hw_key_idx: u8) -> [u8; 1] { [hw_key_idx] }
pub fn disconnect(reason: u16, vif: u8) -> [u8; 4] { let mut out = [0u8; 4]; put16(&mut out, 0, reason); out[2] = vif; out }
/// ME_SET_CONTROL_PORT_REQ: the station's port opened (the host's handshake done) or closed.
pub fn control_port(sta: u8, open: bool) -> [u8; 2] { [sta, open as u8] }

/// SM_CONNECT_IND: the outcome, and where the link is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connected { pub status: u16, pub bssid: [u8; 6], pub roamed: bool, pub vif: u8, pub ap: u8, pub ch: u8, pub qos: bool, pub aid: u16, pub band: u8, pub freq: u16, pub width: u8, pub center1: u32 }
pub const CONNECT_IND_PARAM: usize = 852;
pub fn connect_ind(param: &[u8]) -> Result<Connected, Bad> {
    // Only the fields before the association elements and those after them are read; the elements' lengths are bounded.
    need(param, 836)?;
    let (request, response) = (u16_at(param, 14) as usize, u16_at(param, 16) as usize);
    if request + response > 800 { return Err(Bad::Field("association elements", (request + response) as u32)); }
    Ok(Connected {
        status: u16_at(param, 0), bssid: param[2..8].try_into().unwrap(), roamed: param[8] != 0, vif: param[9], ap: param[10],
        ch: param[11], qos: param[12] != 0, aid: u16_at(param, 820), band: param[822], freq: u16_at(param, 824),
        width: param[826], center1: u32_at(param, 828),
    })
}
/// SM_DISCONNECT_IND: the 802.11 reason, the vif.
pub fn disconnect_ind(param: &[u8]) -> Result<(u16, u8), Bad> { need(param, 3)?; Ok((u16_at(param, 0), param[2])) }

/// The firmware's message channel over the bus: one request at a time, its confirm awaited, the rest handed on.
pub struct Control<'b, S: Sdio> { pub sdio: S, tx: [u8; TX_MAX], rx: &'b mut [u8], pub counts: Counts }

/// The receive buffer: the longest read the chip's status can name.
pub const RX_MAX: usize = bus::RX_BLOCKS_MAX * bus::BLOCK;
/// A confirm awaited this long (Linux's 6 s); the receive status polled at once this many times, then with a pause.
pub const CONFIRM_NS: u64 = 6_000_000_000;
pub const BUSY_POLLS: u32 = 64;
pub const POLL_NS: u64 = 100_000;

/// What went by, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts { pub sent: u32, pub reads: u32, pub records: u32, pub stray: u32, pub bad: u32 }

impl<'b, S: Sdio> Control<'b, S> {
    /// `rx`: RX_MAX bytes; a read longer than a shorter one is drained and refused.
    pub fn new(sdio: S, rx: &'b mut [u8]) -> Self { Control { sdio, tx: [0; TX_MAX], rx, counts: Counts::default() } }

    /// Request `id` sent with `param`, without waiting.
    pub fn post(&mut self, id: u16, param: &[u8]) -> Result<(), Error<S::Fault>> {
        let length = request(&mut self.tx, id, param)?;
        bus::send_message(&mut self.sdio, &mut self.tx, length)?;
        self.counts.sent += 1;
        Ok(())
    }

    /// Request `id` sent and its confirm awaited: the confirm's parameters into `cfm` (as many as fit), their length.
    /// Every other record, and a firmware message that is not the confirm, goes to `other` in order.
    pub fn call(&mut self, id: u16, param: &[u8], cfm: &mut [u8], other: &mut dyn FnMut(Record<'_>)) -> Result<usize, Error<S::Fault>> {
        let confirm = confirm_of(id).ok_or(Error::Record(Bad::Field("request without confirm", id as u32)))?;
        self.post(id, param)?;
        let start = self.sdio.now_ns();
        let mut idle = 0;
        loop {
            let mut found = None;
            let read = self.poll(&mut |record| match record {
                Record::Message(bytes) if found.is_none() => match message(bytes) {
                    Ok(m) if m.id == confirm => {
                        let n = m.param.len().min(cfm.len());
                        cfm[..n].copy_from_slice(&m.param[..n]);
                        found = Some(m.param.len());
                    }
                    _ => other(record),
                },
                _ => other(record),
            })?;
            if let Some(length) = found { return Ok(length); }
            if self.sdio.now_ns().saturating_sub(start) >= CONFIRM_NS { return Err(Error::Timeout(id)); }
            if read { idle = 0; } else if idle < BUSY_POLLS { idle += 1; } else { self.sdio.pause(POLL_NS); }
        }
    }

    /// One receive, its records to `each` in order; whether anything was read. A record that runs past the read is
    /// refused after those before it went.
    pub fn poll(&mut self, each: &mut dyn FnMut(Record<'_>)) -> Result<bool, Error<S::Fault>> {
        let length = bus::receive(&mut self.sdio, self.rx)?;
        if length == 0 { return Ok(false); }
        self.counts.reads += 1;
        for record in bus::records(&self.rx[..length]) {
            match record {
                Ok(record) => { self.counts.records += 1; each(record); }
                Err(bad) => { self.counts.bad += 1; return Err(Error::Record(bad)); }
            }
        }
        Ok(true)
    }
}

/// A message's name, for the log.
pub fn name(id: u16) -> &'static str {
    match id {
        MM_RESET_REQ => "MM_RESET_REQ", MM_CHANNEL_SURVEY_IND => "MM_CHANNEL_SURVEY_IND", MM_RESET_CFM => "MM_RESET_CFM", MM_START_REQ => "MM_START_REQ", MM_START_CFM => "MM_START_CFM",
        MM_VERSION_REQ => "MM_VERSION_REQ", MM_VERSION_CFM => "MM_VERSION_CFM", MM_ADD_IF_REQ => "MM_ADD_IF_REQ", MM_ADD_IF_CFM => "MM_ADD_IF_CFM",
        MM_KEY_ADD_REQ => "MM_KEY_ADD_REQ", MM_KEY_ADD_CFM => "MM_KEY_ADD_CFM", MM_CONNECTION_LOSS_IND => "MM_CONNECTION_LOSS_IND",
        MM_SET_COEX_REQ => "MM_SET_COEX_REQ", MM_SET_COEX_CFM => "MM_SET_COEX_CFM", MM_SET_RF_CALIB_REQ => "MM_SET_RF_CALIB_REQ",
        MM_SET_RF_CALIB_CFM => "MM_SET_RF_CALIB_CFM", MM_GET_MAC_ADDR_REQ => "MM_GET_MAC_ADDR_REQ", MM_GET_MAC_ADDR_CFM => "MM_GET_MAC_ADDR_CFM",
        MM_SET_TXPWR_IDX_LVL_REQ => "MM_SET_TXPWR_IDX_LVL_REQ", MM_SET_TXPWR_IDX_LVL_CFM => "MM_SET_TXPWR_IDX_LVL_CFM",
        MM_SET_STACK_START_REQ => "MM_SET_STACK_START_REQ", MM_SET_STACK_START_CFM => "MM_SET_STACK_START_CFM",
        MM_GET_FW_VERSION_REQ => "MM_GET_FW_VERSION_REQ", MM_GET_FW_VERSION_CFM => "MM_GET_FW_VERSION_CFM",
        DBG_MEM_READ_REQ => "DBG_MEM_READ_REQ", DBG_MEM_READ_CFM => "DBG_MEM_READ_CFM", DBG_MEM_WRITE_REQ => "DBG_MEM_WRITE_REQ",
        DBG_MEM_WRITE_CFM => "DBG_MEM_WRITE_CFM", DBG_ERROR_IND => "DBG_ERROR_IND", DBG_MEM_BLOCK_WRITE_REQ => "DBG_MEM_BLOCK_WRITE_REQ",
        DBG_MEM_BLOCK_WRITE_CFM => "DBG_MEM_BLOCK_WRITE_CFM", DBG_START_APP_REQ => "DBG_START_APP_REQ", DBG_START_APP_CFM => "DBG_START_APP_CFM",
        DBG_MEM_MASK_WRITE_REQ => "DBG_MEM_MASK_WRITE_REQ", DBG_MEM_MASK_WRITE_CFM => "DBG_MEM_MASK_WRITE_CFM",
        DBG_BINDING_REQ => "DBG_BINDING_REQ", DBG_BINDING_CFM => "DBG_BINDING_CFM", DBG_BINDING_IND => "DBG_BINDING_IND",
        SCANU_START_REQ => "SCANU_START_REQ", SCANU_START_CFM => "SCANU_START_CFM", SCANU_RESULT_IND => "SCANU_RESULT_IND",
        SCANU_START_CFM_ADDTIONAL => "SCANU_START_CFM_ADDTIONAL", SCANU_CANCEL_REQ => "SCANU_CANCEL_REQ", SCANU_CANCEL_CFM => "SCANU_CANCEL_CFM",
        ME_CONFIG_REQ => "ME_CONFIG_REQ", ME_CONFIG_CFM => "ME_CONFIG_CFM", ME_CHAN_CONFIG_REQ => "ME_CHAN_CONFIG_REQ",
        ME_CHAN_CONFIG_CFM => "ME_CHAN_CONFIG_CFM", ME_SET_CONTROL_PORT_REQ => "ME_SET_CONTROL_PORT_REQ",
        ME_SET_CONTROL_PORT_CFM => "ME_SET_CONTROL_PORT_CFM", ME_TX_CREDITS_UPDATE_IND => "ME_TX_CREDITS_UPDATE_IND",
        SM_CONNECT_REQ => "SM_CONNECT_REQ", SM_CONNECT_CFM => "SM_CONNECT_CFM", SM_CONNECT_IND => "SM_CONNECT_IND",
        SM_DISCONNECT_REQ => "SM_DISCONNECT_REQ", SM_DISCONNECT_CFM => "SM_DISCONNECT_CFM", SM_DISCONNECT_IND => "SM_DISCONNECT_IND",
        SM_EXTERNAL_AUTH_REQUIRED_IND => "SM_EXTERNAL_AUTH_REQUIRED_IND",
        _ => "?",
    }
}
