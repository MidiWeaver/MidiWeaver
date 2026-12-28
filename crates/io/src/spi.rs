//! Potentiometers on an MCP3008, through `spidev`.

use std::io;

use spidev::{SpiModeFlags, Spidev, SpidevOptions, SpidevTransfer};

/// The MCP3008 takes up to 1.35 MHz when powered with 3.3 V.
const SPEED_HZ: u32 = 1_000_000;

/// A full-duplex exchange with one chip.
pub trait Spi: Send {
    /// Sends `out` while filling `back`, of the same length.
    ///
    /// # Errors
    /// Fails if the bus does.
    fn transfer(&mut self, out: &[u8], back: &mut [u8]) -> io::Result<()>;
}

impl Spi for Spidev {
    fn transfer(&mut self, out: &[u8], back: &mut [u8]) -> io::Result<()> {
        Self::transfer(self, &mut SpidevTransfer::read_write(out, back))
    }
}

/// Opens `/dev/spidev<bus>.<chip_select>`.
///
/// # Errors
/// Fails, with a message for the user, if the device cannot be used.
pub fn open(bus: u8, chip_select: u8) -> Result<Spidev, String> {
    let path = format!("/dev/spidev{bus}.{chip_select}");
    let options = SpidevOptions::new()
        .bits_per_word(8)
        .max_speed_hz(SPEED_HZ)
        .mode(SpiModeFlags::SPI_MODE_0)
        .build();
    Spidev::open(&path)
        .and_then(|mut spi| spi.configure(&options).map(|()| spi))
        .map_err(|error| {
            format!(
                "cannot use {path} ({error}): check that SPI is enabled and that \
                 your user is in the `spi` group"
            )
        })
}

/// Reads one channel, 0 to 7, of an MCP3008: a value from 0 to 1023.
///
/// # Errors
/// Fails if the bus does.
pub fn read_mcp3008(spi: &mut impl Spi, channel: u8) -> io::Result<u16> {
    // Start bit, then single-ended mode and the channel.
    let out = [0x01, 0x80 | ((channel & 7) << 4), 0];
    let mut back = [0; 3];
    spi.transfer(&out, &mut back)?;
    Ok(u16::from(back[1] & 0x03) << 8 | u16::from(back[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chip([u8; 3], Vec<u8>);

    impl Spi for Chip {
        fn transfer(&mut self, out: &[u8], back: &mut [u8]) -> io::Result<()> {
            self.1 = out.to_vec();
            back.copy_from_slice(&self.0);
            Ok(())
        }
    }

    #[test]
    fn the_datasheet_exchange_is_used() {
        // The bits above the ten of the result are undefined.
        let mut chip = Chip([0xFF, 0xFE, 0x01], Vec::new());
        assert_eq!(read_mcp3008(&mut chip, 0).unwrap(), 0x201);
        assert_eq!(chip.1, [0x01, 0x80, 0]);
        chip.0 = [0, 0x03, 0xFF];
        assert_eq!(read_mcp3008(&mut chip, 7).unwrap(), 1023);
        assert_eq!(chip.1, [0x01, 0xF0, 0]);
    }
}
