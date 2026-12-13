//! « Couleur d'accent du Mac » (« du système » on Windows and Linux) : the core does not read
//! the system. Each app reads its accent (`NSColor.controlAccentColor` on the Mac, the registry
//! on Windows, the desktop portal on Linux) and hands it over, resolved as `#rrggbb`, at start
//! and whenever it changes. `MiradorCore::signal_palette` and `accent_palette` derive from it
//! when « Couleur » follows the system (`mirador_core::palette::system_signal_palette`).

use super::{MiradorCore, SignalPalette, signal_palette_view};
use mirador_core::palette;
use std::sync::Mutex;

/// One per process, like the core it serves.
static SYSTEM_ACCENT: Mutex<Option<String>> = Mutex::new(None);

#[uniffi::export]
impl MiradorCore {
    /// The system's accent color as the app resolved it (`#rrggbb`, sRGB); `None` when the
    /// system has none (or it could not be read): the charter's orange then. A change tells
    /// the listener, so the interface takes the new palettes.
    pub fn set_system_accent_color(&self, hex: Option<String>) {
        if remember(hex.as_deref()) {
            self.handle.notify_change();
        }
    }
}

/// The signal colors « Couleur d'accent du Mac » gives for `system_accent` (`#rrggbb`) and a
/// theme, without a running core: for the previews. A gray accent keeps the charter's orange.
#[uniffi::export]
pub fn system_accent_signal_palette(system_accent: Option<String>, dark: bool) -> SignalPalette {
    signal_palette_view(palette::system_signal_palette(
        system_accent.as_deref(),
        dark,
    ))
}

/// The accent colors (« En cours », selection, switches) « Couleur d'accent du Mac » gives for
/// `system_accent` and a theme, without a running core: for the previews.
#[uniffi::export]
pub fn system_accent_run_palette(system_accent: Option<String>, dark: bool) -> SignalPalette {
    signal_palette_view(palette::system_accent_palette(
        system_accent.as_deref(),
        dark,
    ))
}

/// The accent last handed over, normalized.
pub(crate) fn current() -> Option<String> {
    SYSTEM_ACCENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Keeps `hex` (an unreadable one counts as none). True when it changed.
fn remember(hex: Option<&str>) -> bool {
    let next = hex.and_then(palette::normalize_hex);
    let mut current = SYSTEM_ACCENT.lock().unwrap_or_else(|e| e.into_inner());
    if *current == next {
        return false;
    }
    *current = next;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The only test that touches the process-wide accent.
    #[test]
    fn the_accent_is_kept_normalized_and_changes_are_told() {
        assert!(remember(Some("#007AFF")));
        assert_eq!(current().as_deref(), Some("#007aff"));
        assert!(!remember(Some("007aff")), "the same color: nothing to tell");
        assert!(remember(Some("graphite")), "unreadable: none");
        assert_eq!(current(), None);
        assert!(!remember(None));
        assert!(remember(Some("#8e8e93")));
        assert!(remember(None));
    }

    #[test]
    fn the_previews_get_the_cores_colors() {
        let graphite = Some("#8e8e93".to_string());
        // Graphite: the orange signal, a gray accent.
        let signal = system_accent_signal_palette(graphite.clone(), true);
        assert_eq!(signal.signal, palette::DEFAULT_SIGNAL);
        assert_eq!(system_accent_run_palette(graphite, true).signal, "#8e8e93");
        let blue = system_accent_run_palette(Some("#007AFF".into()), true);
        assert_eq!(blue.signal, "#007aff");
        let none = system_accent_signal_palette(None, false);
        assert_eq!(none.signal, palette::DEFAULT_SIGNAL);
    }
}
