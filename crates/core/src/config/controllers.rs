//! What the value of each CC means, unless `as` says otherwise.
//! `docs/reference/midi-messages.md` holds the same table, and a test compares them.

use super::hardware::Reads;

/// Without a default type, the error is the name of the CC: its value is a
/// command or the number of something, not the position of a control.
pub(super) const fn default_reads(cc: u8) -> Result<Reads, &'static str> {
    Ok(match cc {
        // Bank Select.
        0 | 32 => Reads::Selector,
        // Balance and Pan.
        8 | 10 => Reads::Bipolar,
        // Pedals and footswitches, then Local Control.
        64..=69 | 122 => Reads::OnOff,
        84 => return Err("Portamento Control"),
        96 => return Err("Data Increment"),
        97 => return Err("Data Decrement"),
        98 | 99 => return Err("Non-Registered Parameter Number"),
        100 | 101 => return Err("Registered Parameter Number"),
        120 => return Err("All Sound Off"),
        121 => return Err("Reset All Controllers"),
        123 => return Err("All Notes Off"),
        124 => return Err("Omni Mode Off"),
        125 => return Err("Omni Mode On"),
        126 => return Err("Mono Mode On"),
        127 => return Err("Poly Mode On"),
        _ => Reads::Unipolar,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::*;

    /// The rows of the CC table: number, name and default type.
    fn documented() -> BTreeMap<u8, (String, String)> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference/midi-messages.md");
        let text = std::fs::read_to_string(path).unwrap();
        let (_, table) = text.split_once("| CC | Name |").unwrap();
        let mut rows = BTreeMap::new();
        for line in table.lines().skip(2).take_while(|l| l.starts_with('|')) {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let (first, last) = cells[1].split_once("..").unwrap_or((cells[1], cells[1]));
            for cc in first.parse().unwrap()..=last.parse().unwrap() {
                let row = (cells[2].to_owned(), cells[4].to_owned());
                assert!(rows.insert(cc, row).is_none(), "CC {cc} is there twice");
            }
        }
        rows
    }

    #[test]
    fn the_documentation_says_the_same() {
        let rows = documented();
        assert_eq!(rows.len(), 128);
        for (cc, (name, kind)) in rows {
            match default_reads(cc) {
                Ok(reads) => assert_eq!(kind, format!("`{}`", reads.name()), "CC {cc}"),
                Err(expected) => {
                    assert_eq!(kind, "none", "CC {cc}");
                    assert!(name.starts_with(expected), "CC {cc}: {name}");
                }
            }
        }
    }
}
