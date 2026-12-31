#![no_std]
#![no_main]
//! Test-only stand-in for the battery service (QEMU, 100005-APP-0369), put in the place of `battery.elf` on a test's disk.
//! The test's ACPI tables name a serial port's line status and data ports as the embedded controller's two, so init starts
//! it as it starts the service on a laptop; on that port the test writes, a line each, what `sample` is to answer:
//! `CHARGE battery|external|unknown`, `none` (no battery) or `lost` (no reading). Never packaged into the normal OS.
extern crate alloc;
use alloc::string::String;
use mind::abi::{BootInfo, SLOT_DEV0, SLOT_DEV1};
use mind::dev::Ports;
use mind::idl::{battery::{self as api, Error, Filling, SampleData, Supply}, wire};
use mind::ipc::Endpoint;

const RECEIVED: usize = 9;
const DATA_READY: u8 = 1; // the line status register's bit 0 (16550)

fn answer(line: &str) -> Option<Result<(u8, Supply), Error>> {
    match line {
        "none" => return Some(Err(Error::NoBattery)),
        "lost" => return Some(Err(Error::Unavailable)),
        _ => {}
    }
    let (charge, supply) = line.split_once(' ')?;
    let supply = match supply { "battery" => Supply::Battery, "external" => Supply::External, "unknown" => Supply::Unknown, _ => return None };
    Some(Ok((charge.parse().ok()?, supply)))
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let (status, data) = (Ports(SLOT_DEV0), Ports(SLOT_DEV1));
    let (Some((status_port, _)), Some((data_port, _))) = (status.range(), data.range()) else { mind::println!("[BATTERY] STAND-IN: NO PORTS"); return };
    mind::println!("[BATTERY] STAND-IN READY");
    let (mut line, mut now) = (String::new(), Err(Error::Unavailable));
    loop {
        while status.in8(status_port) & DATA_READY != 0 {
            match data.in8(data_port) {
                b'\n' => {
                    if let Some(next) = answer(&line) { now = next; }
                    mind::println!("[BATTERY] STAND-IN: {}", line);
                    line.clear();
                }
                byte => line.push(byte as char),
            }
            mind::time::sleep(1); // QEMU hands on the next byte
        }
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED, 20) else { continue };
        if !request.is_call { continue; }
        let _ = match api::decode(&request, RECEIVED) {
            Err(reason) => wire::reject(reason),
            Ok((api::Request::Sample, call)) => {
                let sampled_ms = mind::time::uptime_ms() as u64;
                let sample = now.map(|(percent, supply)| SampleData { sampled_ms, percent, millivolts: 3700, supply, filling: Filling::Unknown });
                api::reply_sample(call, sample.as_ref().map_err(|e| *e))
            }
            Ok((api::Request::Status, call)) => api::reply_status(call, Err(Error::SampleOnly)),
        };
    }
}
