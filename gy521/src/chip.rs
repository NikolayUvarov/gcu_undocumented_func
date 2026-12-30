//! One opt-in MPU-6050 bench session (100004-MOB-0006).
pub trait Bus {
    type Error;
    fn transfer(&mut self, write: &[u8], out: &mut [u8]) -> Result<(), Self::Error>;
    fn pause(&mut self, ms: usize);
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Bus(E),
    Identity(u8),
    Power(u8),
    Restore(E),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Sample {
    pub acceleration: [i16; 3],
    pub gyro: [i16; 3],
}

const POWER: u8 = 0x6b;
pub const SAMPLES: usize = 16;

pub fn measure<B: Bus>(bus: &mut B, mut emit: impl FnMut(Sample)) -> Result<(), Error<B::Error>> {
    let mut byte = [0];
    bus.transfer(&[0x75], &mut byte).map_err(Error::Bus)?;
    if byte[0] != 0x68 { return Err(Error::Identity(byte[0])); }
    bus.transfer(&[POWER], &mut byte).map_err(Error::Bus)?;
    let asleep = match byte[0] {
        0 => false,
        0x40 => true,
        other => return Err(Error::Power(other)),
    };
    let result = (|| {
        if asleep {
            bus.transfer(&[POWER, 0], &mut []).map_err(Error::Bus)?;
            bus.pause(150);
            bus.transfer(&[POWER], &mut byte).map_err(Error::Bus)?;
            if byte[0] != 0 { return Err(Error::Power(byte[0])); }
        }
        for n in 0..SAMPLES {
            if n > 0 { bus.pause(250); }
            let mut frame = [0; 14];
            bus.transfer(&[0x3b], &mut frame).map_err(Error::Bus)?;
            let word = |i: usize| i16::from_be_bytes([frame[i], frame[i + 1]]);
            emit(Sample { acceleration: [word(0), word(2), word(4)], gyro: [word(8), word(10), word(12)] });
        }
        Ok(())
    })();
    // A failed wake transfer may still have reached the device.
    if asleep { bus.transfer(&[POWER, 0x40], &mut []).map_err(Error::Restore)?; }
    result
}
