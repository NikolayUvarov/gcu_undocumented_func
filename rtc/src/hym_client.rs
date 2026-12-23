// The only RTC authority on the A733 is a badged client with one read shape (205-DRV-0143).
use crate::{a733::Seed, hym8563};
use mind::abi::SLOT_DEV0;
use mind::idl::{i2c, wire};
use mind::ipc::Endpoint;
use mind::time::monotonic_ns;

#[derive(Debug)]
pub enum Fault { Peer, Call, Profile, Bus(i2c::Error) }

struct Client;
impl hym8563::Bus for Client {
    type Error = Fault;

    fn write(&mut self, _: u8, _: &[u8]) -> Result<usize, Fault> { Err(Fault::Profile) }

    fn write_read(&mut self, address: u8, selector: u8, bytes: &mut [u8]) -> Result<usize, Fault> {
        if address != hym8563::ADDRESS || selector != 0 || bytes.len() != 9 { return Err(Fault::Profile); }
        i2c::transfer(Endpoint(SLOT_DEV0), address, &[selector], 9, bytes)
            .map_err(|_| Fault::Call)?.map_err(Fault::Bus)
    }
}

fn profile() -> Result<(), Fault> {
    match i2c::info(Endpoint(SLOT_DEV0)) {
        Ok(Ok(bus)) if bus.base == 0x0708_5000 && bus.hz == 400_000 && !bus.write
            && bus.first == hym8563::ADDRESS && bus.last == bus.first => Ok(()),
        Err(mind::sys::Error::Peer) => Err(Fault::Peer),
        _ => Err(Fault::Profile),
    }
}

pub fn refresh(seed: &mut Seed) {
    if !seed.due(monotonic_ns()) { return; }
    let result = wire::with_timeout(100, || {
        profile().map_err(hym8563::Error::Bus)?;
        seed.sample(&mut Client, monotonic_ns)
    });
    match result {
        Ok((days, seconds)) => {
            mind::println!("[RTC] HYM8563 SEED DAY {} SECOND {} UTC, SETS STAY IN MEMORY", days, seconds);
            // BENCH ONLY, never for landing: the same read of a foreign address, 0x1A, past this client's own check (205-KRN-0360).
            let mut bytes = [0u8; 9];
            let foreign = wire::with_timeout(100, || i2c::transfer(Endpoint(SLOT_DEV0), 0x1A, &[0], 9, &mut bytes));
            mind::println!("[RTC] BENCH: A FOREIGN ADDRESS, 0X1A, ASKED OF THE BUS: {:?}, BYTES {:?}", foreign, bytes);
        }
        Err(e) => {
            if seed.failed(monotonic_ns(), matches!(e, hym8563::Error::Bus(Fault::Peer))) {
                match e {
                    hym8563::Error::Bus(Fault::Bus(f)) => mind::println!("[RTC] HYM8563 I2C {:?}, CLOCK IN MEMORY", f),
                    _ => mind::println!("[RTC] HYM8563 {:?}, CLOCK IN MEMORY", e),
                }
            }
        }
    }
}
