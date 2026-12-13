//! « Couleur d'accent du système » : the shell reads the system's accent color and hands it to
//! the core (`MiradorCore::set_system_accent_color`), which derives the signal and accent
//! palettes from it when « Couleur » follows the system. The core does not read the system.
//!
//! - Windows: `HKCU\Software\Microsoft\Windows\DWM\AccentColor` (`0xAABBGGRR`), the accent of
//!   the title bars and of Start; else Explorer's `AccentColorMenu`, in the same format.
//! - Linux: the desktop portal, `org.freedesktop.appearance` / `accent-color` (GNOME 47 and
//!   later, KDE Plasma 6), sRGB from 0 to 1, out of range for none. Its `SettingChanged` signal
//!   is followed, so a change shows at once.
//! - Elsewhere, or when nothing can be read: none, and the core keeps the charter's orange.
//!
//! Read at start and whenever a window comes back to the front: Windows tells nothing when the
//! accent changes, and a portal may lack the signal. The core tells the interface only when the
//! color really changed.

use crate::desktop::Mirador;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

/// A reading is under way: focus changes in a row start one only.
static READING: AtomicBool = AtomicBool::new(false);

/// Reads the accent off the interface's thread (the portal is a D-Bus call) and hands it over.
pub fn refresh(app: &AppHandle) {
    let Some(core) = app.state::<Mirador>().core.clone() else {
        return;
    };
    if READING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("mirador-accent".into())
        .spawn(move || {
            core.set_system_accent_color(read());
            READING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        READING.store(false, Ordering::Release);
    }
}

/// Follows the system's announcements of a new accent, where it makes them (the Linux portal).
pub fn watch(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    {
        let Some(core) = app.state::<Mirador>().core.clone() else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("mirador-accent-watch".into())
            .spawn(move || {
                // No session bus or no portal: the focus readings remain.
                let _ = portal::follow(|hex| core.set_system_accent_color(hex));
            });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}

/// The accent as `#rrggbb`; `None` when the system has none or it cannot be read.
fn read() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        registry::read()
    }
    #[cfg(target_os = "linux")]
    {
        portal::read()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

/// A registry color, `0xAABBGGRR`, as `#rrggbb` (the alpha is left out).
#[cfg(any(target_os = "windows", test))]
fn hex_from_abgr(value: u32) -> String {
    let [red, green, blue, _alpha] = value.to_le_bytes();
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// The portal's color, sRGB channels from 0 to 1, as `#rrggbb`; out of range (or not a
/// number) is « no accent », as the portal's documentation says.
#[cfg(any(target_os = "linux", test))]
fn hex_from_unit_rgb(red: f64, green: f64, blue: f64) -> Option<String> {
    let channel = |value: f64| {
        (0.0..=1.0)
            .contains(&value)
            .then(|| (value * 255.0).round() as u8)
    };
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        channel(red)?,
        channel(green)?,
        channel(blue)?
    ))
}

#[cfg(target_os = "windows")]
mod registry {
    use windows_registry::CURRENT_USER;

    /// Where Windows keeps its accent, the first that answers.
    const PLACES: [(&str, &str); 2] = [
        (r"Software\Microsoft\Windows\DWM", "AccentColor"),
        (
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
            "AccentColorMenu",
        ),
    ];

    pub fn read() -> Option<String> {
        PLACES.iter().find_map(|(path, name)| {
            let key = CURRENT_USER.open(path).ok()?;
            key.get_u32(name).ok().map(super::hex_from_abgr)
        })
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    const DESTINATION: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const INTERFACE: &str = "org.freedesktop.portal.Settings";
    const NAMESPACE: &str = "org.freedesktop.appearance";
    const KEY: &str = "accent-color";

    fn settings(connection: &Connection) -> zbus::Result<Proxy<'_>> {
        Proxy::new(connection, DESTINATION, PATH, INTERFACE)
    }

    /// `ReadOne` (portal version 2, the one that brought `accent-color`).
    pub fn read() -> Option<String> {
        let connection = Connection::session().ok()?;
        let value: OwnedValue = settings(&connection)
            .ok()?
            .call("ReadOne", &(NAMESPACE, KEY))
            .ok()?;
        hex(&value)
    }

    /// Calls `on_change` with each new accent the portal announces; returns when the bus goes.
    pub fn follow(on_change: impl Fn(Option<String>)) -> zbus::Result<()> {
        let connection = Connection::session()?;
        let proxy = settings(&connection)?;
        for message in proxy.receive_signal("SettingChanged")? {
            let Ok((namespace, key, value)) =
                message.body().deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if namespace == NAMESPACE && key == KEY {
                on_change(hex(&value));
            }
        }
        Ok(())
    }

    /// `(ddd)`, possibly inside a variant (some portals wrap it once more).
    fn hex(value: &Value<'_>) -> Option<String> {
        match value {
            Value::Value(inner) => hex(inner),
            Value::Structure(color) => match color.fields() {
                [Value::F64(red), Value::F64(green), Value::F64(blue)] => {
                    super::hex_from_unit_rgb(*red, *green, *blue)
                }
                _ => None,
            },
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use zbus::zvariant::StructureBuilder;

        #[test]
        fn reads_the_portals_color() {
            let color = || {
                StructureBuilder::new()
                    .add_field(0.207_843_137_254_902_f64)
                    .add_field(0.517_647_058_823_529_4_f64)
                    .add_field(0.894_117_647_058_823_5_f64)
                    .build()
                    .unwrap()
            };
            let plain = Value::Structure(color());
            assert_eq!(hex(&plain).as_deref(), Some("#3584e4"));
            let wrapped = Value::Value(Box::new(Value::Structure(color())));
            assert_eq!(hex(&wrapped).as_deref(), Some("#3584e4"));
            assert_eq!(hex(&Value::from("blue")), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_registrys_color() {
        // Windows' default blue, #0078d7, and a red with another alpha.
        assert_eq!(hex_from_abgr(0xffd7_7800), "#0078d7");
        assert_eq!(hex_from_abgr(0x0000_00ff), "#ff0000");
        assert_eq!(hex_from_abgr(0x8044_6688), "#886644");
    }

    #[test]
    fn reads_the_portals_channels() {
        // GNOME's blue.
        assert_eq!(
            hex_from_unit_rgb(0.207_843, 0.517_647, 0.894_118).as_deref(),
            Some("#3584e4")
        );
        assert_eq!(hex_from_unit_rgb(0.0, 1.0, 0.0).as_deref(), Some("#00ff00"));
        // Out of range: no accent.
        assert_eq!(hex_from_unit_rgb(-1.0, -1.0, -1.0), None);
        assert_eq!(hex_from_unit_rgb(0.5, 1.2, 0.5), None);
        assert_eq!(hex_from_unit_rgb(f64::NAN, 0.5, 0.5), None);
    }
}
