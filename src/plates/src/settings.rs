//! Plates' settings that belong to no tile: `settings.json` beside `rack.json` in Plates' data
//! folder, such as `{"sound":false}`. A missing or broken file, or a missing setting, takes the
//! default.

use std::{fs, io, path::Path};

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Whether a timer that runs out rings the tone, which the bell in the grip band turns on
    /// and off.
    pub sound: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { sound: true }
    }
}

pub fn load(path: &Path) -> Settings {
    let saved: Option<Value> = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let default = Settings::default();
    Settings {
        sound: saved
            .as_ref()
            .and_then(|v| v.get("sound"))
            .and_then(Value::as_bool)
            .unwrap_or(default.sound),
    }
}

/// Writes the settings to `path`, so a crash mid-save leaves the old settings whole. A setting
/// the rack doesn't change, such as `relay`, which you write by hand, stays as it was.
pub fn save(settings: Settings, path: &Path) -> io::Result<()> {
    let mut body = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    body["sound"] = json!(settings.sound);
    plates_core::store::write_whole(path, body.to_string().as_bytes())
}

/// The relay the link uses, from `relay` in `settings.json`: missing for n0's relays, a relay's
/// URL for your own, or `"off"` for none, which leaves the link on the local network
/// (record/areas/link/01-link.md#saving). You change it by editing the file while Plates is
/// closed, as nothing on the rack does.
pub fn relay(path: &Path) -> plates_link::Relay {
    let saved: Option<Value> = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    match saved
        .as_ref()
        .and_then(|v| v.get("relay"))
        .and_then(Value::as_str)
    {
        Some("off") => plates_link::Relay::Off,
        Some(url) if !url.trim().is_empty() => plates_link::Relay::Custom(url.trim().to_string()),
        _ => plates_link::Relay::N0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_load_back_and_a_broken_file_takes_the_default() {
        let dir = std::env::temp_dir().join(format!("plates-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(load(&path), Settings::default());
        save(Settings { sound: false }, &path).unwrap();
        assert_eq!(load(&path), Settings { sound: false });
        fs::write(&path, "{").unwrap();
        assert_eq!(load(&path), Settings::default());
    }

    #[test]
    fn the_relay_you_wrote_stays_when_the_bell_saves() {
        let dir = std::env::temp_dir().join(format!("plates-relay-{}", std::process::id()));
        let path = dir.join("settings.json");
        assert_eq!(relay(&path), plates_link::Relay::N0);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, r#"{"relay":"https://relay.example.com"}"#).unwrap();
        save(Settings { sound: false }, &path).unwrap();
        assert_eq!(
            relay(&path),
            plates_link::Relay::Custom("https://relay.example.com".into())
        );
        assert_eq!(load(&path), Settings { sound: false });
        fs::write(&path, r#"{"relay":"off"}"#).unwrap();
        assert_eq!(relay(&path), plates_link::Relay::Off);
    }
}
