//! Switches on an MCP23017: its registers through `i2c-dev`, its INTA wire
//! through a `gpiochip`.

use std::io;
use std::time::Duration;

use gpiocdev::Request;
use gpiocdev::line::{Bias, EdgeDetection, Value};
use i2cdev::core::I2CDevice;
use i2cdev::linux::LinuxI2CDevice;

// Register addresses, with port A of each pair first (IOCON.BANK = 0).
const IODIR: u8 = 0x00;
const IPOL: u8 = 0x02;
const GPINTEN: u8 = 0x04;
const INTCON: u8 = 0x08;
const IOCON: u8 = 0x0A;
const GPPU: u8 = 0x0C;
const GPIO: u8 = 0x12;

/// INTA signals both ports. It is driven low when an input changes.
const IOCON_MIRROR: u8 = 0x40;
/// Pins 0 to 6. Pin 7 of each port can only be an output.
const INPUTS: u8 = 0x7F;

/// The registers of one chip.
pub trait Registers: Send {
    /// # Errors
    /// Fails if the bus does.
    fn read(&mut self, register: u8) -> io::Result<u8>;

    /// # Errors
    /// Fails if the bus does.
    fn write(&mut self, register: u8, value: u8) -> io::Result<()>;
}

/// The INTA wire of one chip.
pub trait Interrupt: Send {
    /// Waits until the wire falls, or until `timeout`.
    ///
    /// # Errors
    /// Fails if the GPIO does.
    fn wait(&mut self, timeout: Duration) -> io::Result<()>;

    /// Whether the wire is still low.
    ///
    /// # Errors
    /// Fails if the GPIO does.
    fn pending(&mut self) -> io::Result<bool>;
}

/// Makes pins 0 to 6 of both ports inputs with pull-ups, which raise INTA when
/// they change.
///
/// # Errors
/// Fails if the chip does not answer.
pub fn configure(chip: &mut impl Registers) -> io::Result<()> {
    chip.write(IOCON, IOCON_MIRROR)?;
    for port in [0, 1] {
        chip.write(IODIR + port, INPUTS)?;
        chip.write(IPOL + port, 0)?;
        chip.write(GPPU + port, INPUTS)?;
        // Compared with the previous value of the pin.
        chip.write(INTCON + port, 0)?;
        chip.write(GPINTEN + port, INPUTS)?;
    }
    Ok(())
}

/// The levels of ports A and B. Reading them lets INTA rise again.
///
/// # Errors
/// Fails if the bus does.
pub fn read_ports(chip: &mut impl Registers) -> io::Result<[u8; 2]> {
    Ok([chip.read(GPIO)?, chip.read(GPIO + 1)?])
}

impl Registers for LinuxI2CDevice {
    fn read(&mut self, register: u8) -> io::Result<u8> {
        self.smbus_read_byte_data(register)
            .map_err(io::Error::other)
    }

    fn write(&mut self, register: u8, value: u8) -> io::Result<()> {
        self.smbus_write_byte_data(register, value)
            .map_err(io::Error::other)
    }
}

/// Opens the chip at `address` on `/dev/i2c-<bus>`.
///
/// # Errors
/// Fails, with a message for the user, if the bus cannot be used.
pub fn open(bus: u8, address: u8) -> Result<LinuxI2CDevice, String> {
    let path = format!("/dev/i2c-{bus}");
    LinuxI2CDevice::new(&path, address.into()).map_err(|error| {
        format!(
            "cannot use {path} ({error}): check that I2C is enabled and that \
             your user is in the `i2c` group"
        )
    })
}

/// A Pi header GPIO.
pub struct Gpio {
    request: Request,
    offset: u32,
}

/// Watches `GPIO<number>` of the Pi header, whichever chip carries it.
///
/// # Errors
/// Fails, with a message for the user, if the GPIO cannot be used.
pub fn open_interrupt(number: u8) -> Result<Gpio, String> {
    let name = format!("GPIO{number}");
    let line = gpiocdev::find_named_line(&name).ok_or_else(|| {
        format!("cannot find {name}: check that your user is in the `gpio` group")
    })?;
    let offset = line.info.offset;
    let request = Request::builder()
        .on_chip(line.chip)
        .with_consumer("midiweaver")
        .with_line(offset)
        .as_input()
        .with_bias(Bias::PullUp)
        .with_edge_detection(EdgeDetection::FallingEdge)
        .request()
        .map_err(|error| format!("cannot use {name}: {error}"))?;
    Ok(Gpio { request, offset })
}

impl Interrupt for Gpio {
    fn wait(&mut self, timeout: Duration) -> io::Result<()> {
        let mut timeout = timeout;
        // Every queued edge is taken: the chip is read once for all of them.
        while self
            .request
            .wait_edge_event(timeout)
            .map_err(io::Error::other)?
        {
            self.request.read_edge_event().map_err(io::Error::other)?;
            timeout = Duration::ZERO;
        }
        Ok(())
    }

    fn pending(&mut self) -> io::Result<bool> {
        let level = self.request.value(self.offset).map_err(io::Error::other)?;
        Ok(level == Value::Inactive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Chip(Vec<(u8, u8)>);

    impl Registers for Chip {
        fn read(&mut self, register: u8) -> io::Result<u8> {
            Ok(register)
        }

        fn write(&mut self, register: u8, value: u8) -> io::Result<()> {
            self.0.push((register, value));
            Ok(())
        }
    }

    #[test]
    fn inputs_pull_ups_and_interrupts_are_set_on_both_ports() {
        let mut chip = Chip::default();
        configure(&mut chip).unwrap();
        chip.0.sort_unstable();
        assert_eq!(
            chip.0,
            [
                (0x00, 0x7F),
                (0x01, 0x7F),
                (0x02, 0),
                (0x03, 0),
                (0x04, 0x7F),
                (0x05, 0x7F),
                (0x08, 0),
                (0x09, 0),
                (0x0A, 0x40),
                (0x0C, 0x7F),
                (0x0D, 0x7F),
            ]
        );
        assert_eq!(read_ports(&mut chip).unwrap(), [0x12, 0x13]);
    }
}
