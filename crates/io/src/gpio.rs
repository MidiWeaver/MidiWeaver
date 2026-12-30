//! The GPIOs of the Pi header, through a `gpiochip`: the switches and encoders
//! wired to them, and the INTA wire of an MCP23017.

use std::io;
use std::time::Duration;

use gpiocdev::line::{Bias, EdgeDetection, EdgeKind, Offset, Value};
use gpiocdev::{FoundLine, Request};

/// The changes that the kernel keeps until they are read. This is the most that
/// it accepts.
const QUEUE: u32 = 1024;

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

/// The GPIOs that switches and encoders are wired to.
pub trait Contacts: Send {
    /// Waits for the next change, or until `timeout`. Returns the number of the
    /// GPIO and whether its contact is closed. No change is left out.
    ///
    /// # Errors
    /// Fails if the GPIOs do.
    fn next(&mut self, timeout: Duration) -> io::Result<Option<(u8, bool)>>;

    /// Whether the contact of this GPIO is closed now.
    ///
    /// # Errors
    /// Fails if the GPIO does.
    fn is_closed(&mut self, number: u8) -> io::Result<bool>;
}

/// Finds `GPIO<number>` of the Pi header, whichever chip carries it.
fn find(number: u8) -> Result<FoundLine, String> {
    let name = format!("GPIO{number}");
    let line = gpiocdev::find_named_line(&name).or_else(|| {
        // Some systems name a few GPIOs after their other use. The numbers of
        // the header are then those of the chip.
        let mut line = gpiocdev::find_named_line("GPIO17")?;
        (line.info.offset == 17).then(|| {
            line.info.offset = number.into();
            line
        })
    });
    line.ok_or_else(|| format!("cannot find {name}: check that your user is in the `gpio` group"))
}

/// The wire of an interrupt.
pub struct Wire {
    request: Request,
    offset: Offset,
}

/// Watches `GPIO<number>` of the Pi header.
///
/// # Errors
/// Fails, with a message for the user, if the GPIO cannot be used.
pub fn open_interrupt(number: u8) -> Result<Wire, String> {
    let line = find(number)?;
    let offset = line.info.offset;
    let request = Request::builder()
        .on_chip(line.chip)
        .with_consumer("midiweaver")
        .with_line(offset)
        .as_input()
        .with_bias(Bias::PullUp)
        .with_edge_detection(EdgeDetection::FallingEdge)
        .request()
        .map_err(|error| format!("cannot use GPIO{number}: {error}"))?;
    Ok(Wire { request, offset })
}

impl Interrupt for Wire {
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

/// Several GPIOs with the pull-up of the Pi.
pub struct Header {
    request: Request,
    /// The number of each GPIO, and its place on the chip.
    lines: Vec<(u8, Offset)>,
}

/// Watches these GPIOs of the Pi header.
///
/// # Errors
/// Fails, with a message for the user, if one of them cannot be used.
pub fn open_contacts(numbers: &[u8]) -> Result<Header, String> {
    let mut lines = Vec::new();
    let mut chip = None;
    for number in numbers {
        let line = find(*number)?;
        lines.push((*number, line.info.offset));
        if *chip.get_or_insert_with(|| line.chip.clone()) != line.chip {
            return Err(format!(
                "GPIO{number} is not on the same chip as the others"
            ));
        }
    }
    let offsets: Vec<Offset> = lines.iter().map(|(_, offset)| *offset).collect();
    let request = Request::builder()
        .on_chip(chip.unwrap_or_default())
        .with_consumer("midiweaver")
        .with_kernel_event_buffer_size(QUEUE)
        .with_lines(&offsets)
        .as_input()
        .with_bias(Bias::PullUp)
        .with_edge_detection(EdgeDetection::BothEdges)
        .request()
        .map_err(|error| {
            let names: Vec<_> = numbers.iter().map(|n| format!("GPIO{n}")).collect();
            format!("cannot use {}: {error}", names.join(", "))
        })?;
    Ok(Header { request, lines })
}

impl Contacts for Header {
    fn next(&mut self, timeout: Duration) -> io::Result<Option<(u8, bool)>> {
        let waiting = self.request.wait_edge_event(timeout);
        if !waiting.map_err(io::Error::other)? {
            return Ok(None);
        }
        let event = self.request.read_edge_event().map_err(io::Error::other)?;
        let line = self.lines.iter().find(|(_, o)| *o == event.offset);
        // To ground when it closes.
        Ok(line.map(|(number, _)| (*number, event.kind == EdgeKind::Falling)))
    }

    fn is_closed(&mut self, number: u8) -> io::Result<bool> {
        let line = self.lines.iter().find(|(n, _)| *n == number);
        let (_, offset) = line.ok_or(io::ErrorKind::NotFound)?;
        let level = self.request.value(*offset).map_err(io::Error::other)?;
        Ok(level == Value::Inactive)
    }
}
