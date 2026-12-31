//! Who may use the page: those who have typed the code that a command shows on
//! the Pi. Their browser then keeps a longer key.

use std::env;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Without those that look like others.
const LETTERS: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";
const CODE: usize = 8;
const KEY: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Access {
    code: String,
    key: String,
}

impl Access {
    /// Those of this user, made the first time.
    pub fn open(file: &Path) -> Result<Self, String> {
        match fs::read_to_string(file) {
            Ok(text) => match Self::parse(&text) {
                Some(access) => Ok(access),
                None => Self::renew(file),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::renew(file),
            Err(error) => Err(format!("{}: {error}", file.display())),
        }
    }

    /// The browsers that know the last code have to give the new one.
    pub fn renew(file: &Path) -> Result<Self, String> {
        let make = || {
            let access = Self {
                code: random(CODE)?,
                key: random(KEY)?,
            };
            if let Some(folder) = file.parent() {
                DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(folder)?;
            }
            // Never half written, even if two programs do it.
            let new = file.with_extension(format!("{}.tmp", std::process::id()));
            let mut options = OpenOptions::new();
            let options = options.write(true).create(true).truncate(true).mode(0o600);
            let mut written = options.open(&new)?;
            writeln!(written, "{}\n{}", access.code, access.key)?;
            written.sync_all()?;
            fs::rename(&new, file)?;
            Ok(access)
        };
        make().map_err(|error: io::Error| format!("{}: {error}", file.display()))
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let (code, key) = (lines.next()?, lines.next()?);
        (code.len() == CODE && key.len() == KEY).then(|| Self {
            code: code.into(),
            key: key.into(),
        })
    }

    /// In two halves, which are easier to copy.
    pub fn code(&self) -> String {
        let (first, second) = self.code.split_at(CODE / 2);
        format!("{first}-{second}")
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    /// Whether this is the code, however it is typed.
    pub fn is_code(&self, typed: &str) -> bool {
        let typed = typed.chars().filter(char::is_ascii_alphanumeric);
        let typed: String = typed.map(|c| c.to_ascii_lowercase()).collect();
        is_same(&typed, &self.code)
    }

    pub fn is_key(&self, key: &str) -> bool {
        is_same(key, &self.key)
    }
}

/// Takes as long wherever the difference is, which tells nothing of the secret.
fn is_same(given: &str, secret: &str) -> bool {
    let pairs = given.bytes().zip(secret.bytes());
    given.len() == secret.len() && pairs.fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

fn random(length: usize) -> io::Result<String> {
    let mut source = File::open("/dev/urandom")?;
    let mut text = String::new();
    while text.len() < length {
        let mut byte = [0];
        source.read_exact(&mut byte)?;
        // Beyond 31, no letter: each one is as likely as the others.
        if let Some(letter) = LETTERS.get(usize::from(byte[0] & 31)) {
            text.push((*letter).into());
        }
    }
    Ok(text)
}

/// Not in the folder of the configuration, which can be shared.
pub fn file() -> Result<PathBuf, String> {
    let set = |name| env::var_os(name).map(PathBuf::from);
    let state = set("XDG_STATE_HOME").filter(|folder| folder.is_absolute());
    let state = state.or_else(|| Some(set("HOME")?.join(".local/state")));
    let state = state.ok_or("`HOME` is not set")?;
    Ok(state.join("midiweaver/web-access"))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_code_is_kept_until_it_is_renewed() {
        let folder = env::temp_dir().join(format!("midiweaver-{}-access", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let file = folder.join("state/web-access");
        let access = Access::open(&file).unwrap();
        assert_eq!(Access::open(&file).unwrap(), access);
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        assert!(access.is_code(&access.code()));
        assert!(access.is_code(&format!(" {} ", access.code().to_uppercase())));
        assert!(!access.is_code(""));
        assert!(!access.is_code(&access.code()[1..]));
        assert!(access.is_key(access.key()));
        assert!(!access.is_key(&access.code()));

        let renewed = Access::renew(&file).unwrap();
        assert_eq!(Access::open(&file).unwrap(), renewed);
        assert!(!renewed.is_code(&access.code()) && !renewed.is_key(access.key()));

        // One that a program did not write is replaced.
        fs::write(&file, "").unwrap();
        assert!(!Access::open(&file).unwrap().is_code(""));
        fs::remove_dir_all(folder).unwrap();
    }
}
