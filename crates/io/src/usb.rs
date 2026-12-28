//! What Linux knows of the USB device behind a sound card, read from sysfs.

use std::fs;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usb {
    /// `vendor:product`, in lowercase hexadecimal.
    pub id: String,
    /// Many devices have none.
    pub serial: Option<String>,
    /// Where the device is plugged, such as `1-1.3`.
    pub path: String,
}

/// `None` if the card is not a USB device. `sys` is `/sys`, or a copy of its
/// layout in tests.
#[must_use]
pub fn of_card(sys: &Path, card: i32) -> Option<Usb> {
    if card < 0 {
        return None;
    }
    // Usually a link to one interface of the USB device, below the device.
    let link = sys.join(format!("class/sound/card{card}/device"));
    let interface = fs::canonicalize(link).ok()?;
    let device = interface
        .ancestors()
        .find(|dir| dir.join("idVendor").is_file())?;

    let read = |file: &str| {
        let text = fs::read_to_string(device.join(file)).ok()?;
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let id = format!("{}:{}", read("idVendor")?, read("idProduct")?);
    Some(Usb {
        id: id.to_ascii_lowercase(),
        serial: read("serial"),
        path: device.file_name()?.to_str()?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    use super::*;

    /// A card linked to `target`, which is relative to the root.
    fn tree(name: &str, target: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("midiweaver-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(target)).unwrap();
        fs::create_dir_all(root.join("class/sound/card1")).unwrap();
        symlink(root.join(target), root.join("class/sound/card1/device")).unwrap();
        for (file, content) in files {
            fs::write(root.join(file), content).unwrap();
        }
        root
    }

    #[test]
    fn a_usb_card_is_identified() {
        let root = tree(
            "usb",
            "devices/usb1/1-1/1-1.3/1-1.3:1.0",
            &[
                ("devices/usb1/1-1/1-1.3/idVendor", "1C75\n"),
                ("devices/usb1/1-1/1-1.3/idProduct", "0288\n"),
                ("devices/usb1/1-1/1-1.3/serial", "ABC 123\n"),
                // The hub above must not be taken for the device.
                ("devices/usb1/1-1/idVendor", "0424\n"),
            ],
        );
        assert_eq!(
            of_card(&root, 1),
            Some(Usb {
                id: "1c75:0288".into(),
                serial: Some("ABC 123".into()),
                path: "1-1.3".into(),
            })
        );
        assert_eq!(of_card(&root, 2), None);
        assert_eq!(of_card(&root, -1), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_card_that_is_not_usb_is_not() {
        let root = tree("soc", "devices/platform/soc/audio", &[]);
        assert_eq!(of_card(&root, 1), None);
        fs::remove_dir_all(root).unwrap();
    }
}
