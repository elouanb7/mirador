//! What Linear's things look like: their color as `#rrggbb`, a person's initials. Linear gives
//! both; what it leaves out, or gives unreadable, is worked out here, so that the interfaces
//! always have something to draw.

use super::User;

/// Linear's own gray, for what has no color.
pub const GRAY: &str = "#95a2b3";

/// A person without a color of their own: one of these, always the same for the same person. No
/// orange among them: in Mirador it says « à toi ».
const PEOPLE: [&str; 8] = [
    "#5e6ad2", "#26b5ce", "#0f783c", "#b8487d", "#4ea7fc", "#8f6fd6", "#2a8f9a", "#c0485b",
];

/// `#rrggbb` in lowercase, from `#rrggbb` or `#rgb`; `None` for anything else.
pub fn color(text: Option<&str>) -> Option<String> {
    let digits = text?.trim().strip_prefix('#')?.to_ascii_lowercase();
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        6 => Some(format!("#{digits}")),
        3 => Some(digits.chars().fold("#".into(), |mut hex, c| {
            hex.extend([c, c]);
            hex
        })),
        _ => None,
    }
}

/// [`color`], or [`GRAY`].
pub fn color_or_gray(text: Option<&str>) -> String {
    color(text).unwrap_or_else(|| GRAY.to_string())
}

/// The color of a state: Linear's, else the one it gives to a new state of this category.
pub fn state_color(text: Option<&str>, kind: &str) -> String {
    color(text).unwrap_or_else(|| {
        match kind {
            "backlog" => "#bec2c8",
            "unstarted" => "#e2e2e2",
            "started" => "#f2c94c",
            "completed" => "#5e6ad2",
            _ => GRAY,
        }
        .to_string()
    })
}

/// A person, with Linear's initials and color when it gave them. An account made without a name
/// has its address in place of it: `display_name`, the part Linear shows, is better then.
pub fn person(
    id: &str,
    name: &str,
    display_name: Option<&str>,
    initials: Option<&str>,
    background: Option<&str>,
) -> User {
    let name = name.trim();
    let display_name = display_name.map(str::trim).filter(|n| !n.is_empty());
    let shown = match display_name {
        Some(display) if name.is_empty() || name.contains('@') => display,
        _ => name,
    };
    // Linear's initials of an address are its first letters: « EL » for nobody's name.
    let initials = initials
        .map(str::trim)
        .filter(|i| !i.is_empty() && i.chars().count() <= 3 && !name.contains('@'))
        .map(str::to_uppercase)
        .unwrap_or_else(|| initials_of(shown));
    User {
        id: id.to_string(),
        name: shown.to_string(),
        initials,
        color: color(background).unwrap_or_else(|| {
            let seed = if id.is_empty() { shown } else { id };
            let sum = seed
                .bytes()
                .fold(0u32, |sum, b| sum.wrapping_mul(31).wrapping_add(b.into()));
            PEOPLE[sum as usize % PEOPLE.len()].to_string()
        }),
    }
}

/// « Camille Dupont » gives « CD », « Elouan » « E », « jean.dupont@exemple.fr » « JD ».
pub fn initials_of(name: &str) -> String {
    let name = name.split('@').next().unwrap_or_default();
    let letters: Vec<char> = name
        .split(|c: char| c.is_whitespace() || matches!(c, '.' | '_' | '-' | '+'))
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .collect();
    match letters.as_slice() {
        [] => "?".to_string(),
        [only] => only.to_uppercase().to_string(),
        [first, .., last] => format!("{}{}", first.to_uppercase(), last.to_uppercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_checked() {
        assert_eq!(color(Some("#5E6AD2")).as_deref(), Some("#5e6ad2"));
        assert_eq!(color(Some(" #abc ")).as_deref(), Some("#aabbcc"));
        for bad in ["", "5e6ad2", "#5e6ad", "#5e6adg", "red", "#5e6ad2ff"] {
            assert_eq!(color(Some(bad)), None, "{bad}");
        }
        assert_eq!(color_or_gray(None), GRAY);
        assert_eq!(state_color(Some("#f2c94c"), "started"), "#f2c94c");
        assert_eq!(state_color(None, "completed"), "#5e6ad2");
        assert_eq!(state_color(Some("?"), "other"), GRAY);
    }

    #[test]
    fn people_have_initials_and_a_color() {
        assert_eq!(initials_of("Camille Dupont"), "CD");
        assert_eq!(initials_of("élouan"), "É");
        assert_eq!(initials_of("jean.dupont@exemple.fr"), "JD");
        assert_eq!(initials_of("elouan7@exemple.fr"), "E");
        assert_eq!(initials_of("  "), "?");

        let named = person(
            "u1",
            "Camille Dupont",
            Some("camille"),
            Some("cd"),
            Some("#26B5CE"),
        );
        assert_eq!(
            (named.name.as_str(), named.initials.as_str()),
            ("Camille Dupont", "CD")
        );
        assert_eq!(named.color, "#26b5ce");
        // Signed up without a name: what Linear shows, not the address.
        let address = person(
            "u2",
            "elouan7@exemple.fr",
            Some("elouan7"),
            Some("EL"),
            None,
        );
        assert_eq!(
            (address.name.as_str(), address.initials.as_str()),
            ("elouan7", "E")
        );
        assert!(PEOPLE.contains(&address.color.as_str()));
        assert_eq!(
            address.color,
            person("u2", "Autre", None, None, None).color,
            "always the same"
        );
        let bare = person("u3", "elouan7@exemple.fr", None, None, None);
        assert_eq!(
            (bare.name.as_str(), bare.initials.as_str()),
            ("elouan7@exemple.fr", "E")
        );
    }
}
