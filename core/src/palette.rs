//! The signal color and what derives from it (cahier des charges, Réglages › Apparence: « Le
//! réglage vit dans le cœur »). The user picks one of nine medium hues; the text on it, its soft
//! background and its text version follow, so every interface draws the same colors.
//!
//! The charter's orange keeps the charter's hand-tuned values (`tokens.json`). Another hue is
//! derived:
//! - `on_signal`: ink (#1d1d1f) or white, whichever contrasts more with the signal (WCAG ratio);
//! - `signal_soft`: an 18 % tint of the signal over white (light) or over the dark paper #1c1c1e;
//! - `signal_text`: the signal itself when it reaches 4.5:1 on the card (#ffffff light, #2c2c2e
//!   dark), else the same hue and saturation, darker (light) or lighter (dark), until it does.
//!
//! Applied to the charter's orange, the derivation gives on-signal #1d1d1f (as the charter),
//! signal-soft #fbe7d9 / #412c21 (charter #fcebdd / #3d2a1c) and signal-text #c05815 / #e8772e
//! (charter #b5561a at 4.9:1, and #f09a5c, lighter than the 4.5:1 minimum asks).
//!
//! « Couleur d'accent du système » takes the system's accent instead of a swatch. The core
//! does not read the system: the app hands it the accent, resolved as `#rrggbb`, and the same
//! derivation applies. A near-gray accent (Graphite on a Mac) only drives the accent: the signal
//! keeps the charter's orange, or nothing would stand out from « Au repos ».

/// The charter's orange: `signal` in `tokens.json`.
pub const DEFAULT_SIGNAL: &str = "#e8772e";
/// Ink, for text on a light signal.
pub const INK: &str = "#1d1d1f";
pub const WHITE: &str = "#ffffff";
/// Where `signal_text` must be readable: the card, light and dark.
pub const LIGHT_CARD: &str = "#ffffff";
pub const DARK_CARD: &str = "#2c2c2e";
/// Under the soft tint in dark mode: the dark paper.
pub const DARK_PAPER: &str = "#1c1c1e";
/// Share of the signal in `signal_soft`.
pub const SOFT_TINT: f64 = 0.18;
/// WCAG AA for body text.
pub const MIN_TEXT_CONTRAST: f64 = 4.5;
/// WCAG AA for a shape against what surrounds it (a dot, a ring, a button's fill).
pub const MIN_FILL_CONTRAST: f64 = 3.0;

/// One color of the « Couleur du signal » row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Swatch {
    /// In French, translated where shown ([`crate::i18n::translate`]).
    pub name: &'static str,
    pub hex: &'static str,
}

/// The prototype's nine swatches (`SWATCHES` in `docs/charte/components/bundle.js`). The first
/// is the charter's orange: choosing it stores no color.
pub const SWATCHES: &[Swatch] = &[
    Swatch {
        name: tr_key!("Orange (par défaut)"),
        hex: DEFAULT_SIGNAL,
    },
    Swatch {
        name: tr_key!("Corail"),
        hex: "#e0604f",
    },
    Swatch {
        name: tr_key!("Rose"),
        hex: "#d94a73",
    },
    Swatch {
        name: tr_key!("Violet"),
        hex: "#9a5bd0",
    },
    Swatch {
        name: tr_key!("Indigo"),
        hex: "#5b5fc7",
    },
    Swatch {
        name: tr_key!("Bleu"),
        hex: "#2f74c0",
    },
    Swatch {
        name: tr_key!("Sarcelle"),
        hex: "#2a8f9a",
    },
    Swatch {
        name: tr_key!("Vert"),
        hex: "#3f9a5c",
    },
    Swatch {
        name: tr_key!("Graphite"),
        hex: "#6e6e73",
    },
];

/// The four signal colors of a theme, as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalPalette {
    /// Fill: the dot, the counter, the Allow button.
    pub signal: String,
    /// Text and icons on `signal`.
    pub on_signal: String,
    /// Background of the « En attente » badge, halo of a waiting card.
    pub signal_soft: String,
    /// The signal as text, on the card or on `signal_soft`.
    pub signal_text: String,
}

/// The palette for the user's setting: `None` (or the charter's orange) is the charter.
pub fn signal_palette(signal_color: Option<&str>, dark: bool) -> SignalPalette {
    match signal_color.and_then(Rgb::parse) {
        Some(color) if color != rgb(DEFAULT_SIGNAL) => derive_palette(color, dark),
        _ => charter_palette(dark),
    }
}

/// The charter's values for its orange (`tokens.json`).
pub fn charter_palette(dark: bool) -> SignalPalette {
    let (text, soft) = if dark {
        ("#f09a5c", "#3d2a1c")
    } else {
        ("#b5561a", "#fcebdd")
    };
    SignalPalette {
        signal: DEFAULT_SIGNAL.to_string(),
        on_signal: INK.to_string(),
        signal_soft: soft.to_string(),
        signal_text: text.to_string(),
    }
}

/// The accent (« En cours », selection, switches, focus) from the signal palette of the same
/// theme: one « Couleur » drives both. Dark: the signal itself. Light: its text version, darker,
/// so a thin ring or a focus outline stays visible on white. The text on it is ink or white,
/// whichever contrasts more.
pub fn accent_palette(signal: &SignalPalette, dark: bool) -> SignalPalette {
    let fill_hex = if dark {
        &signal.signal
    } else {
        &signal.signal_text
    };
    let fill = rgb(fill_hex);
    let (ink, white) = (rgb(INK), rgb(WHITE));
    let on = if contrast(fill, ink) >= contrast(fill, white) {
        ink
    } else {
        white
    };
    SignalPalette {
        signal: fill.hex(),
        on_signal: on.hex(),
        signal_soft: signal.signal_soft.clone(),
        signal_text: signal.signal_text.clone(),
    }
}

/// Below this OKLCH chroma, the system's accent reads as gray: Graphite on a Mac (#8e8e93,
/// 0.007), Windows' steel and storm grays (0.004 to 0.03), GNOME's Slate (#6f8396, 0.037), a
/// near-black or near-white accent. The hues the systems offer start well above (Windows'
/// camouflage #847545 0.069, teals 0.09, Mac and GNOME blues 0.16 to 0.22).
pub const GRAY_ACCENT_CHROMA: f64 = 0.05;

/// « Couleur d'accent du système » : the signal from the accent the app read (`#rrggbb`).
/// A gray accent, or none (a system without one), keeps the charter's orange: what waits for
/// an answer must stand out from the gray of « Au repos ».
pub fn system_signal_palette(system_accent: Option<&str>, dark: bool) -> SignalPalette {
    match system_accent.and_then(Rgb::parse) {
        Some(color) if !color.is_near_gray() => derive_palette(system_fill(color, dark), dark),
        _ => charter_palette(dark),
    }
}

/// « Couleur d'accent du système » : the accent (« En cours », selection, switches, focus)
/// from the system's own, gray included, derived as a swatch's would be. Without one, the
/// charter's orange, like the signal.
pub fn system_accent_palette(system_accent: Option<&str>, dark: bool) -> SignalPalette {
    let base = match system_accent.and_then(Rgb::parse) {
        Some(color) => derive_palette(system_fill(color, dark), dark),
        None => charter_palette(dark),
    };
    accent_palette(&base, dark)
}

/// The system's accent as a fill in a theme: itself when it shows on the card
/// ([`MIN_FILL_CONTRAST`]), else darker on the light card, lighter on the dark one, until it
/// does. The swatches are medium hues; a system's accent can be anything (a pale yellow, a navy,
/// near-black). The Mac's own accents pass as they are, but for yellow, orange and green on
/// white, and purple on the dark card (lighter there, as the Mac's dark variant is).
fn system_fill(color: Rgb, dark: bool) -> Rgb {
    let card = rgb(if dark { DARK_CARD } else { LIGHT_CARD });
    reaching(color, card, MIN_FILL_CONTRAST, !dark)
}

/// Derives the palette from any signal color (see the module's documentation).
pub fn derive_palette(signal: Rgb, dark: bool) -> SignalPalette {
    let ink = rgb(INK);
    let white = rgb(WHITE);
    let on_signal = if contrast(signal, ink) >= contrast(signal, white) {
        ink
    } else {
        white
    };
    let (soft_base, card) = if dark {
        (rgb(DARK_PAPER), rgb(DARK_CARD))
    } else {
        (white, rgb(LIGHT_CARD))
    };
    SignalPalette {
        signal: signal.hex(),
        on_signal: on_signal.hex(),
        signal_soft: signal.mix(soft_base, SOFT_TINT).hex(),
        signal_text: readable_on(signal, card, !dark).hex(),
    }
}

/// `color` when it reaches [`MIN_TEXT_CONTRAST`] on `background`; otherwise the smallest change
/// of its HSL lightness (down when `darker`, up otherwise) that does.
fn readable_on(color: Rgb, background: Rgb, darker: bool) -> Rgb {
    reaching(color, background, MIN_TEXT_CONTRAST, darker)
}

/// `color` when it reaches `ratio` on `background`; otherwise the smallest change of its HSL
/// lightness (down when `darker`, up otherwise) that does.
fn reaching(color: Rgb, background: Rgb, ratio: f64, darker: bool) -> Rgb {
    if contrast(color, background) >= ratio {
        return color;
    }
    let (hue, saturation, lightness) = color.hsl();
    // Black always passes on the light card, white on the dark one.
    let (mut pass, mut fail) = if darker {
        (0.0, lightness)
    } else {
        (1.0, lightness)
    };
    for _ in 0..32 {
        let middle = (pass + fail) / 2.0;
        if contrast(Rgb::from_hsl(hue, saturation, middle), background) >= ratio {
            pass = middle;
        } else {
            fail = middle;
        }
    }
    Rgb::from_hsl(hue, saturation, pass)
}

/// `#rrggbb` in lower case, from `#rrggbb` or `rrggbb` in any case.
pub fn normalize_hex(text: &str) -> Option<String> {
    Rgb::parse(text).map(Rgb::hex)
}

/// WCAG contrast ratio, from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// For the constants of this module, which are valid.
fn rgb(hex: &str) -> Rgb {
    Rgb::parse(hex).unwrap_or(Rgb { r: 0, g: 0, b: 0 })
}

/// An sRGB channel (0 to 255) as linear light (0 to 1).
fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

impl Rgb {
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.trim();
        let hex = hex.strip_prefix('#').unwrap_or(hex);
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self {
            r: channel(0)?,
            g: channel(2)?,
            b: channel(4)?,
        })
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// WCAG relative luminance.
    pub fn luminance(self) -> f64 {
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// Chroma in OKLCH (Björn Ottosson's OKLab, as CSS Color 4): 0 for a gray, about 0.15 to
    /// 0.25 for a vivid hue, the same for any lightness.
    pub fn oklch_chroma(self) -> f64 {
        let (r, g, b) = (linear(self.r), linear(self.g), linear(self.b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        let a = 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s;
        let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s;
        a.hypot(b)
    }

    /// Too little hue to stand out as a signal ([`GRAY_ACCENT_CHROMA`]).
    pub fn is_near_gray(self) -> bool {
        self.oklch_chroma() < GRAY_ACCENT_CHROMA
    }

    /// `weight` of `self` over `base` (sRGB values, as CSS `color-mix` does).
    fn mix(self, base: Rgb, weight: f64) -> Rgb {
        let channel = |top: u8, under: u8| {
            (f64::from(top) * weight + f64::from(under) * (1.0 - weight)).round() as u8
        };
        Rgb {
            r: channel(self.r, base.r),
            g: channel(self.g, base.g),
            b: channel(self.b, base.b),
        }
    }

    /// Hue in turns (0 to 1), saturation and lightness (0 to 1).
    fn hsl(self) -> (f64, f64, f64) {
        let (r, g, b) = (
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
        );
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let lightness = (max + min) / 2.0;
        let delta = max - min;
        if delta == 0.0 {
            return (0.0, 0.0, lightness);
        }
        let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
        let hue = if max == r {
            ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        (hue / 6.0, saturation, lightness)
    }

    fn from_hsl(hue: f64, saturation: f64, lightness: f64) -> Rgb {
        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let sector = hue * 6.0;
        let x = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
        let (r, g, b) = match sector as u32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let m = lightness - chroma / 2.0;
        let channel = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
        Rgb {
            r: channel(r),
            g: channel(g),
            b: channel(b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_accent_follows_the_one_color() {
        // Dark: the charter's orange itself, ink on it.
        let dark = accent_palette(&charter_palette(true), true);
        assert_eq!(dark.signal, DEFAULT_SIGNAL);
        assert_eq!(dark.on_signal, INK);
        // Light: the darker text orange, readable as a ring or a focus outline on white.
        let light = accent_palette(&charter_palette(false), false);
        assert_eq!(light.signal, "#b5561a");
        assert!(contrast(rgb(&light.signal), rgb(WHITE)) >= 4.5);
        assert!(contrast(rgb(&light.signal), rgb(&light.on_signal)) >= 4.5);
        // Any other color: the text on the accent stays readable.
        for swatch in SWATCHES {
            for dark in [false, true] {
                let accent = accent_palette(&signal_palette(Some(swatch.hex), dark), dark);
                let ratio = contrast(rgb(&accent.signal), rgb(&accent.on_signal));
                assert!(ratio >= 3.0, "{} ({dark}): {ratio}", swatch.name);
            }
        }
    }

    /// Largest difference between two colors, channel by channel.
    fn distance(a: &str, b: &str) -> u8 {
        let (a, b) = (rgb(a), rgb(b));
        [a.r.abs_diff(b.r), a.g.abs_diff(b.g), a.b.abs_diff(b.b)]
            .into_iter()
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn the_default_is_the_charter() {
        assert_eq!(
            signal_palette(None, false),
            SignalPalette {
                signal: "#e8772e".into(),
                on_signal: "#1d1d1f".into(),
                signal_soft: "#fcebdd".into(),
                signal_text: "#b5561a".into(),
            }
        );
        assert_eq!(signal_palette(Some("#E8772E"), true), charter_palette(true));
        assert_eq!(
            signal_palette(Some("pas une couleur"), true).signal_text,
            "#f09a5c"
        );
    }

    #[test]
    fn deriving_the_charter_orange_comes_close_to_the_charter() {
        let orange = rgb(DEFAULT_SIGNAL);
        let light = derive_palette(orange, false);
        assert_eq!(light.signal, "#e8772e");
        assert_eq!(light.on_signal, "#1d1d1f");
        assert_eq!(light.signal_soft, "#fbe7d9");
        assert!(distance(&light.signal_soft, "#fcebdd") <= 4);
        assert_eq!(light.signal_text, "#c05815");
        assert!(distance(&light.signal_text, "#b5561a") <= 11);

        let dark = derive_palette(orange, true);
        assert_eq!(dark.on_signal, "#1d1d1f");
        assert_eq!(dark.signal_soft, "#412c21");
        assert!(distance(&dark.signal_soft, "#3d2a1c") <= 5);
        // Already 4.7:1 on the dark card: kept as is (the charter lightens it further).
        assert_eq!(dark.signal_text, "#e8772e");
    }

    #[test]
    fn every_swatch_gives_readable_colors() {
        for swatch in SWATCHES {
            let color = rgb(swatch.hex);
            for dark in [false, true] {
                let palette = derive_palette(color, dark);
                let card = rgb(if dark { DARK_CARD } else { LIGHT_CARD });
                let text = rgb(&palette.signal_text);
                assert!(
                    contrast(text, card) >= MIN_TEXT_CONTRAST,
                    "{} text on card",
                    swatch.name
                );
                let on = rgb(&palette.on_signal);
                let other = if on == rgb(INK) { WHITE } else { INK };
                assert!(contrast(on, color) >= contrast(rgb(other), color));
            }
        }
        // Violet is the one where the contrast ratio and the prototype's threshold disagree.
        assert_eq!(derive_palette(rgb("#9a5bd0"), false).on_signal, "#ffffff");
        assert_eq!(derive_palette(rgb("#2f74c0"), false).signal_text, "#2f74c0");
    }

    #[test]
    fn chroma_tells_grays_from_hues() {
        let chroma = |hex: &str| rgb(hex).oklch_chroma();
        assert!(chroma("#8c8c8c") < 1e-6, "a pure gray");
        // Gray, though tinted: Graphite (Mac), Slate (GNOME), Steel and Storm (Windows).
        for gray in [
            "#8e8e93", "#6f8396", "#69797e", "#4c4a48", "#1a1a1a", "#f2f2f2",
        ] {
            assert!(rgb(gray).is_near_gray(), "{gray}: {}", chroma(gray));
        }
        // The hues the systems offer, the least vivid first (Windows' camouflage, teals).
        for hue in [
            "#847545", "#2d7d9a", "#007aff", "#0078d7", "#3584e4", "#ffc600",
        ] {
            assert!(!rgb(hue).is_near_gray(), "{hue}: {}", chroma(hue));
        }
        // Every swatch but Graphite is a hue.
        for swatch in SWATCHES {
            assert_eq!(
                rgb(swatch.hex).is_near_gray(),
                swatch.name == "Graphite",
                "{}",
                swatch.name
            );
        }
        assert!((chroma(DEFAULT_SIGNAL) - 0.162).abs() < 0.005);
    }

    #[test]
    fn a_system_hue_drives_the_signal_and_the_accent() {
        // Blues of the Mac, Windows and GNOME: shown on both cards, derived as they are.
        for hex in ["#007AFF", "#0078d7", "#3584e4"] {
            for dark in [false, true] {
                let signal = system_signal_palette(Some(hex), dark);
                assert_eq!(signal, derive_palette(rgb(hex), dark), "{hex} {dark}");
                assert_eq!(
                    system_accent_palette(Some(hex), dark),
                    accent_palette(&signal, dark)
                );
            }
        }
        // The Mac's blue: itself in the dark, its text version on white.
        assert_eq!(
            system_accent_palette(Some("#007aff"), true).signal,
            "#007aff"
        );
        let light = system_accent_palette(Some("#007aff"), false);
        assert!(contrast(rgb(&light.signal), rgb(WHITE)) >= MIN_TEXT_CONTRAST);
        assert_eq!(light.on_signal, WHITE);
    }

    #[test]
    fn a_system_accent_too_close_to_the_card_is_moved_off_it() {
        let hue = |hex: &str| rgb(hex).hsl().0;
        // The Mac's yellow on white: darker, the same hue, a fill that shows.
        let yellow = system_signal_palette(Some("#ffc600"), false);
        let fill = rgb(&yellow.signal);
        assert!(contrast(fill, rgb(WHITE)) >= MIN_FILL_CONTRAST);
        assert!(
            contrast(fill, rgb(WHITE)) < MIN_FILL_CONTRAST + 0.1,
            "no darker than needed"
        );
        assert!((hue(&yellow.signal) - hue("#ffc600")).abs() < 0.01);
        // ...and kept as it is in the dark.
        assert_eq!(
            system_signal_palette(Some("#ffc600"), true).signal,
            "#ffc600"
        );
        // The Mac's purple on the dark card: lighter, as the Mac's own dark variant.
        let purple = system_accent_palette(Some("#953d96"), true);
        assert!(contrast(rgb(&purple.signal), rgb(DARK_CARD)) >= MIN_FILL_CONTRAST);
        assert_eq!(
            system_signal_palette(Some("#953d96"), false).signal,
            "#953d96"
        );
        // A navy, a pastel, white, black: the accent's ring shows on the card, the signal's
        // text reads (the grays keep the charter's signal).
        for hex in ["#0a1f44", "#f19cbb", "#ffffff", "#000000"] {
            for dark in [false, true] {
                let card = rgb(if dark { DARK_CARD } else { LIGHT_CARD });
                let accent = system_accent_palette(Some(hex), dark);
                assert!(
                    contrast(rgb(&accent.signal), card) >= MIN_FILL_CONTRAST,
                    "{hex} {dark}"
                );
                let signal = system_signal_palette(Some(hex), dark);
                if !rgb(hex).is_near_gray() {
                    assert!(contrast(rgb(&signal.signal), card) >= MIN_FILL_CONTRAST);
                }
                let text = contrast(rgb(&signal.signal_text), card);
                assert!(text >= MIN_TEXT_CONTRAST, "{hex} {dark}");
            }
        }
        assert!(!rgb("#0a1f44").is_near_gray() && !rgb("#f19cbb").is_near_gray());
    }

    #[test]
    fn a_gray_system_accent_keeps_the_orange_signal() {
        for dark in [false, true] {
            for gray in ["#8e8e93", "#6f8396", "#1a1a1a"] {
                assert_eq!(
                    system_signal_palette(Some(gray), dark),
                    charter_palette(dark),
                    "{gray}"
                );
            }
            // The accent follows the gray, readable as a ring on the card.
            let accent = system_accent_palette(Some("#8e8e93"), dark);
            assert!(rgb(&accent.signal).is_near_gray());
            let card = rgb(if dark { DARK_CARD } else { LIGHT_CARD });
            assert!(contrast(rgb(&accent.signal), card) >= 3.0, "{dark}");
            assert!(contrast(rgb(&accent.signal), rgb(&accent.on_signal)) >= 3.0);
        }
        assert_eq!(
            system_accent_palette(Some("#8e8e93"), true).signal,
            "#8e8e93"
        );
        // In the light theme, darker: the text version of the gray.
        let light = system_accent_palette(Some("#8e8e93"), false);
        assert!(contrast(rgb(&light.signal), rgb(WHITE)) >= MIN_TEXT_CONTRAST);
    }

    #[test]
    fn without_a_system_accent_the_charter_stays() {
        for dark in [false, true] {
            for none in [None, Some("pas une couleur")] {
                assert_eq!(system_signal_palette(none, dark), charter_palette(dark));
                assert_eq!(
                    system_accent_palette(none, dark),
                    accent_palette(&charter_palette(dark), dark)
                );
            }
        }
    }

    #[test]
    fn parses_and_converts() {
        assert_eq!(normalize_hex(" E0604F "), Some("#e0604f".into()));
        assert_eq!(normalize_hex("#e0604"), None);
        assert_eq!(normalize_hex("#gg604f"), None);
        assert!((contrast(rgb("#000000"), rgb("#ffffff")) - 21.0).abs() < 1e-9);
        for swatch in SWATCHES {
            let color = rgb(swatch.hex);
            let (h, s, l) = color.hsl();
            assert_eq!(Rgb::from_hsl(h, s, l), color, "{}", swatch.name);
        }
    }
}
