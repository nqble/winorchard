//! Saves, deletes and restores what an app left in the registry: a key with everything in it, or a single value (a
//! startup entry). Only below `HKEY_CURRENT_USER\Software`. What can't be saved exactly isn't deleted.

use std::io::{self, ErrorKind};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, REG_OPTION_OPEN_LINK, RegType};
use winreg::{RegKey, RegValue};

use super::guard::is_shared_name;

const ROOT: &str = r"HKEY_CURRENT_USER\";
/// Windows keeps a link's target in a value of this name.
const LINK_TARGET: &str = "SymbolicLinkValue";
/// How `String` shows letters it couldn't read: such a name couldn't be written back.
const UNREADABLE: char = '\u{FFFD}';

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Value {
    name: String,
    /// Windows' number for the type.
    kind: u32,
    /// In Base64.
    bytes: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Key {
    values: Vec<Value>,
    keys: Vec<(String, Key)>,
}

/// The path below `HKEY_CURRENT_USER`.
pub fn path(place: &str) -> Option<&str> {
    place.strip_prefix(ROOT)
}

/// The same, if an app's own key may have it: in `Software`, and never one that is Windows'
/// or shared, nor anything inside one.
pub fn own_key(place: &str) -> Option<&str> {
    let path = path(place)?;
    let mut names = path.split('\\');
    let is_in_software = names.next()?.eq_ignore_ascii_case("Software");
    let inside: Vec<&str> = names.collect();
    let is_own = !inside.is_empty() && !inside.iter().any(|name| name.is_empty() || is_shared_name(name));
    (is_in_software && is_own && !is_link(path)).then_some(path)
}

/// The key and the name of a value, from the place shown for a startup entry.
pub fn split_value(place: &str) -> Option<(&str, &str)> {
    path(place)?.rsplit_once('\\')
}

pub fn has_key(path: &str) -> bool {
    user().open_subkey(path).is_ok()
}

pub fn save_key(path: &str) -> io::Result<Key> {
    if is_link(path) {
        return Err(io::Error::other("a link"));
    }
    let key = user().open_subkey(path)?;
    let values = key.enum_values().map(|value| {
        let (name, value) = value?;
        Value::of(name, value)
    });
    let names = key.enum_keys().collect::<io::Result<Vec<String>>>()?;
    let keys = names.into_iter().map(|name| {
        let inside = save_key(&format!(r"{path}\{}", readable(&name)?))?;
        Ok((name, inside))
    });
    Ok(Key {
        values: values.collect::<io::Result<_>>()?,
        keys: keys.collect::<io::Result<_>>()?,
    })
}

pub fn delete_key(path: &str) -> io::Result<()> {
    user().delete_subkey_all(path)
}

/// Adds what is missing. What is there already stays as it is.
pub fn restore_key(path: &str, saved: &Key) -> io::Result<()> {
    let (key, _) = user().create_subkey(path)?;
    for value in &saved.values {
        if is_missing(key.get_raw_value(&value.name))? {
            key.set_raw_value(&value.name, &value.as_raw()?)?;
        }
    }
    let mut inside = saved.keys.iter();
    inside.try_for_each(|(name, saved)| restore_key(&format!(r"{path}\{name}"), saved))
}

/// `None` when there is no such value.
pub fn save_value(key: &str, name: &str) -> io::Result<Option<Value>> {
    let found = user().open_subkey(key).and_then(|key| key.get_raw_value(name));
    match found {
        Ok(value) => Value::of(name.into(), value).map(Some),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn delete_value(key: &str, name: &str) -> io::Result<()> {
    user().create_subkey(key)?.0.delete_value(name)
}

pub fn restore_value(key: &str, value: &Value) -> io::Result<()> {
    let raw = value.as_raw()?;
    user().create_subkey(key)?.0.set_raw_value(&value.name, &raw)
}

impl Value {
    fn of(name: String, value: RegValue) -> io::Result<Self> {
        readable(&name)?;
        Ok(Self {
            name,
            kind: value.vtype as u32,
            bytes: BASE64.encode(&value.bytes),
        })
    }

    fn as_raw(&self) -> io::Result<RegValue> {
        use RegType::*;
        let kinds = [
            REG_NONE,
            REG_SZ,
            REG_EXPAND_SZ,
            REG_BINARY,
            REG_DWORD,
            REG_DWORD_BIG_ENDIAN,
            REG_LINK,
            REG_MULTI_SZ,
            REG_RESOURCE_LIST,
            REG_FULL_RESOURCE_DESCRIPTOR,
            REG_RESOURCE_REQUIREMENTS_LIST,
            REG_QWORD,
        ];
        let kind = kinds.into_iter().find(|kind| kind.clone() as u32 == self.kind);
        Ok(RegValue {
            vtype: kind.ok_or(ErrorKind::InvalidData)?,
            bytes: BASE64.decode(&self.bytes).map_err(io::Error::other)?,
        })
    }
}

fn user() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
}

fn is_missing(found: io::Result<RegValue>) -> io::Result<bool> {
    match found {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

fn readable(name: &str) -> io::Result<&str> {
    let is_readable = !name.contains(UNREADABLE);
    is_readable
        .then_some(name)
        .ok_or_else(|| io::Error::other("a name that can't be read"))
}

/// Whether the key, or one around it, is a link: what it shows lies elsewhere.
fn is_link(path: &str) -> bool {
    let ends = path.match_indices('\\').map(|(at, _)| at).chain([path.len()]);
    ends.map(|end| &path[..end]).any(|part| {
        let itself = user().open_subkey_with_options_flags(part, REG_OPTION_OPEN_LINK, KEY_READ);
        itself.is_ok_and(|key| key.get_raw_value(LINK_TARGET).is_ok())
    })
}

/// On a key of their own under `HKCU\Software`, deleted afterwards.
#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct TestKey(pub String);

    impl TestKey {
        pub fn new(name: &str) -> Self {
            let path = format!(r"Software\WinOrchard tests\{name} {}", std::process::id());
            user().create_subkey(&path).unwrap();
            Self(path)
        }

        /// A made-up app's settings: every common type, and a key in a key.
        pub fn fill(&self) -> String {
            let path = format!(r"{}\Example Player", self.0);
            let (key, _) = user().create_subkey(&path).unwrap();
            key.set_value("", &"default").unwrap();
            key.set_value("Volume", &7u32).unwrap();
            let raw = |vtype, bytes: &[u8]| RegValue {
                vtype,
                bytes: bytes.into(),
            };
            key.set_raw_value("Folder", &raw(RegType::REG_EXPAND_SZ, b"%\0T\0%\0\0\0"))
                .unwrap();
            key.set_raw_value("Blob", &raw(RegType::REG_BINARY, &[0, 255, 1]))
                .unwrap();
            key.create_subkey(r"Recent\Empty").unwrap();
            key.create_subkey("Recent").unwrap().0.set_value("1", &"é").unwrap();
            path
        }

        /// The key is deleted when the first part goes.
        pub fn fill_and_keep(self) -> (Self, String) {
            let path = self.fill();
            (self, path)
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = user().delete_subkey_all(&self.0);
            let _ = user().delete_subkey(r"Software\WinOrchard tests");
        }
    }

    #[test]
    fn a_key_goes_and_comes_back_the_same() {
        let test = TestKey::new("key");
        let path = test.fill();
        let saved = save_key(&path).unwrap();
        assert_eq!((saved.values.len(), saved.keys.len()), (4, 1));
        // It has to survive the journal too.
        let saved: Key = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        delete_key(&path).unwrap();
        assert!(!has_key(&path));
        restore_key(&path, &saved).unwrap();
        assert_eq!(save_key(&path).unwrap(), saved);
    }

    #[test]
    fn restoring_adds_what_is_missing_and_changes_nothing_else() {
        let test = TestKey::new("half");
        let path = test.fill();
        let saved = save_key(&path).unwrap();
        let (key, _) = user().create_subkey(&path).unwrap();
        key.delete_subkey_all("Recent").unwrap();
        key.set_value("Volume", &9u32).unwrap();
        restore_key(&path, &saved).unwrap();
        assert_eq!(key.get_value::<u32, _>("Volume").unwrap(), 9);
        assert_eq!(
            key.open_subkey("Recent").unwrap().get_value::<String, _>("1").unwrap(),
            "é"
        );
    }

    #[test]
    fn a_value_goes_and_comes_back_the_same() {
        let test = TestKey::new("value");
        let path = test.fill();
        let saved = save_value(&path, "Folder").unwrap().unwrap();
        delete_value(&path, "Folder").unwrap();
        assert_eq!(save_value(&path, "Folder").unwrap(), None);
        restore_value(&path, &saved).unwrap();
        assert_eq!(save_value(&path, "Folder").unwrap(), Some(saved));
    }

    #[test]
    fn only_an_apps_own_key_passes() {
        for place in [
            r"HKEY_CURRENT_USER\Software",
            r"HKEY_CURRENT_USER\Software\",
            r"HKEY_CURRENT_USER\Software\Microsoft",
            r"HKEY_CURRENT_USER\Software\microsoft\Windows",
            r"HKEY_CURRENT_USER\Software\Example\\Player",
            r"HKEY_CURRENT_USER\Software\Classes\Example",
            r"HKEY_CURRENT_USER\Environment",
            r"HKEY_CURRENT_USER\Control Panel\Example",
            r"HKEY_LOCAL_MACHINE\Software\Example",
            r"Software\Example",
        ] {
            assert_eq!(own_key(place), None, "{place}");
        }
        assert_eq!(
            own_key(r"HKEY_CURRENT_USER\Software\Example\Player"),
            Some(r"Software\Example\Player")
        );
    }
}
