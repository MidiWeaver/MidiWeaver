//! A configuration around a single patch, to try it without any device.

use std::path::Path;

use toml::{Table, Value};

use super::fields::Problems;
use super::patch::{self, PortType, Target};
use super::tap::Tap;
use super::{Changes, Config, Files, load_all};

/// The device that all the controls belong to.
const CONTROLS: &str = "controls";
/// How many controls each of its channels has.
const PER_CHANNEL: usize = 64;

/// Something of the patch that can be played or moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Handle {
    /// A device of its own: a position among [`Stage::devices`].
    Keys(usize),
    /// A CC of the controls, and how it is read.
    Control { channel: u8, cc: u8, reads: Reads },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    Unipolar,
    Bipolar,
    OnOff,
    Selector { positions: u8 },
}

pub(crate) struct Stage {
    pub config: Config,
    /// The inputs of the patch, then the parameters that a control can move,
    /// after a `$`.
    pub handles: Vec<(String, Handle)>,
    /// The names of the devices that play.
    pub devices: Vec<String>,
    /// The device of the controls.
    pub controls: String,
    /// The outputs of the patch, with their names in the configuration.
    pub outputs: Vec<(String, String)>,
    /// For each flow, what comes in, and what comes out of each node.
    pub taps: Vec<Vec<Tap>>,
}

/// `text` is that of a patch.
///
/// # Errors
/// Returns what is wrong in it.
pub(crate) fn stage(text: &str, tempo: &str) -> Result<Stage, Vec<String>> {
    let mut problems = Problems::default();
    let Some(patch) = patch::parse(text, &mut problems) else {
        let errors = problems.errors.into_iter();
        return Err(errors.map(|problem| problem.reason).collect());
    };
    let mut handles = Vec::new();
    let mut devices = Vec::new();
    let mut hardware = Table::from_iter([(CONTROLS.to_owned(), device())]);
    let mut count = 0;
    let mut control = |hardware: &mut Table, kind: PortType, positions: Option<u8>| {
        let place = |number: usize| u8::try_from(number).unwrap_or(u8::MAX);
        let (channel, cc) = (place(count / PER_CHANNEL + 1), place(count % PER_CHANNEL));
        let name = format!("control-{count}");
        count += 1;
        hardware.insert(name.clone(), cc_input(channel, cc, kind.name()));
        let reads = match kind {
            PortType::Bipolar => Reads::Bipolar,
            PortType::OnOff => Reads::OnOff,
            PortType::Selector => Reads::Selector {
                positions: positions.unwrap_or(2),
            },
            PortType::Midi | PortType::Unipolar => Reads::Unipolar,
        };
        (name, Handle::Control { channel, cc, reads })
    };

    let mut inputs = Table::new();
    for (input, port) in &patch.inputs {
        let (name, handle) = if port.kind == PortType::Midi {
            let name = format!("keys-{}", devices.len());
            devices.push(name.clone());
            hardware.insert(name.clone(), device());
            (name, Handle::Keys(devices.len() - 1))
        } else {
            control(&mut hardware, port.kind, port.positions)
        };
        inputs.insert(input.clone(), name.into());
        handles.push((input.clone(), handle));
    }
    let mut params = Table::new();
    for (name, param) in &patch.params {
        if patch.targets().any(|target| target == Target::Param(name)) {
            // A flow sets it.
            params.insert(name.clone(), param.sample());
        } else if let Some(kind) = param.follows() {
            let (control, handle) = control(&mut hardware, kind, param.positions());
            params.insert(name.clone(), control.into());
            handles.push((format!("${name}"), handle));
        } else {
            params.insert(name.clone(), param.sample());
        }
    }
    let outputs: Vec<(String, String)> = patch
        .outputs
        .keys()
        .enumerate()
        .map(|(place, name)| (name.clone(), format!("output-{place}")))
        .collect();

    let connected = outputs.iter();
    let connected = connected.map(|(own, name)| (own.clone(), Value::from(name.as_str())));
    let route = Table::from_iter([
        ("use".to_owned(), "trial".into()),
        ("inputs".to_owned(), inputs.into()),
        ("outputs".to_owned(), Table::from_iter(connected).into()),
        ("params".to_owned(), params.into()),
    ]);
    let devices_out = outputs.iter().map(|(_, name)| (name.clone(), device()));
    let hardware = Table::from_iter([
        ("inputs".to_owned(), hardware.into()),
        ("outputs".to_owned(), Table::from_iter(devices_out).into()),
    ]);
    let clock = Table::from_iter([("tempo".to_owned(), tempo.into())]);
    let setup = Table::from_iter([
        ("clock".to_owned(), clock.into()),
        ("routes".to_owned(), Value::Array(vec![route.into()])),
    ]);
    let changes = Changes::from([
        ("hardware.toml".into(), Some(hardware.to_string())),
        ("setup.toml".into(), Some(setup.to_string())),
        ("patches/trial.toml".into(), Some(text.to_owned())),
    ]);
    let taps: Vec<Vec<Tap>> = patch
        .lengths()
        .map(|nodes| (0..=nodes).map(|_| Tap::default()).collect())
        .collect();
    let files = Files {
        // Nothing is read from this folder.
        dir: Path::new("built-in"),
        changes: &changes,
        seen: None,
        taps: Some(&taps),
    };
    let config = load_all(files).0.map_err(|errors| {
        let errors = errors.into_iter();
        errors.map(|error| error.reason).collect::<Vec<_>>()
    })?;
    Ok(Stage {
        config,
        handles,
        devices,
        controls: CONTROLS.into(),
        outputs,
        taps,
    })
}

fn device() -> Value {
    Table::from_iter([
        ("type".to_owned(), Value::from("midi")),
        ("device".to_owned(), "none".into()),
    ])
    .into()
}

fn cc_input(channel: u8, cc: u8, kind: &str) -> Value {
    Table::from_iter([
        ("type".to_owned(), Value::from("cc")),
        ("source".to_owned(), CONTROLS.into()),
        ("channel".to_owned(), i64::from(channel).into()),
        ("cc".to_owned(), i64::from(cc).into()),
        ("as".to_owned(), kind.into()),
    ])
    .into()
}
