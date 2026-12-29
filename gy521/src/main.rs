#![no_std]
#![no_main]
// H5 bench only. The service enforces the same address and register restrictions.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_DEV0};
use mind::idl::i2c;
use mind::ipc::Endpoint;

mod chip;
#[path = "../../common/sunxi_i2c_clients.rs"]
mod clients;

struct Client;
impl chip::Bus for Client {
    type Error = i2c::Error;
    fn transfer(&mut self, write: &[u8], out: &mut [u8]) -> Result<(), Self::Error> {
        let n = i2c::transfer(Endpoint(SLOT_DEV0), clients::GY521_ADDRESS, write, out.len() as u8, out)
            .map_err(|_| i2c::Error::Bus)??;
        if n == out.len() { Ok(()) } else { Err(i2c::Error::Bus) }
    }
    fn pause(&mut self, ms: usize) { mind::time::sleep(ms); }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("gy521 — H5 bench, sixteen raw accelerometer and gyro samples. Requires gy521@68 and a dedicated I2C client.");
    if mind::process::args_str().trim() != "gy521@68" || mind::dev::cap_info(SLOT_DEV0).0 != CAP_KIND_ENDPOINT {
        mind::println!("[GY521] NEEDS gy521@68 AND AN I2C CLIENT");
        return;
    }
    match i2c::info(Endpoint(SLOT_DEV0)) {
        Ok(Ok(b)) if b.base == clients::H5_TWI0 && b.first == clients::GY521_ADDRESS && b.last == b.first && b.write => {}
        _ => { mind::println!("[GY521] H5 TWI0 GRANT REFUSED"); return; }
    }
    let result = chip::measure(&mut Client, |sample| {
        mind::println!("[GY521] WHO_AM_I 0x68 ACCEL {:?} GYRO {:?}", sample.acceleration, sample.gyro);
    });
    mind::println!("[GY521] DONE {:?}", result);
}
