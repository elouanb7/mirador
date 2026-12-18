//! The ports of a copy: a range of its own, so that two development servers run side by side.
//! Kept in its record ([`super::IsolatedCopy::ports`]): every Mirador on the machine sees the
//! ranges taken, and a range is free again once its copy is removed.

use serde::{Deserialize, Serialize};

/// Where the ranges are taken: under the ports systems hand out on their own (49152 and up on
/// macOS and Windows), above those development servers use by default.
pub const FIRST_PORT: u16 = 41_000;
pub const LAST_PORT: u16 = 48_999;
/// Ranges start on a multiple of this, from [`FIRST_PORT`].
const STEP: u16 = 10;

/// A copy's range: `first` and the `count - 1` after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ports {
    pub first: u16,
    pub count: u16,
}

impl Ports {
    pub fn last(&self) -> u16 {
        self.first + self.count.saturating_sub(1)
    }

    fn overlaps(&self, other: &Ports) -> bool {
        self.first <= other.last() && other.first <= self.last()
    }

    /// « 41020 » or « 41020 à 41029 ».
    pub fn label(&self) -> String {
        if self.count <= 1 {
            self.first.to_string()
        } else {
            tr!("{0} à {1}", self.first, self.last())
        }
    }

    /// What the copy's commands and its session are given.
    pub fn environment(&self) -> Vec<(String, String)> {
        vec![
            ("MIRADOR_PORT".into(), self.first.to_string()),
            ("MIRADOR_PORT_COUNT".into(), self.count.to_string()),
            ("PORT".into(), self.first.to_string()),
        ]
    }
}

/// The first range of `count` ports that no copy holds (`taken`) and where `is_free` finds
/// nothing listening; `None` for no port, or when none is left.
pub fn reserve(count: u16, taken: &[Ports], is_free: impl Fn(u16) -> bool) -> Option<Ports> {
    if count == 0 {
        return None;
    }
    let mut first = FIRST_PORT;
    while first.checked_add(count - 1)? <= LAST_PORT {
        let range = Ports { first, count };
        if !taken.iter().any(|other| range.overlaps(other))
            && (range.first..=range.last()).all(&is_free)
        {
            return Some(range);
        }
        first = first.checked_add(STEP)?;
    }
    None
}

/// Nothing listens on `port` on this machine's own address.
pub fn is_free(port: u16) -> bool {
    std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_taken_where_nothing_is() {
        let all_free = |_| true;
        assert_eq!(reserve(0, &[], all_free), None);
        let first = reserve(10, &[], all_free).unwrap();
        assert_eq!(
            first,
            Ports {
                first: 41_000,
                count: 10
            }
        );
        assert_eq!(first.label(), "41000 à 41009");
        let second = reserve(10, &[first], all_free).unwrap();
        assert_eq!(second.first, 41_010);
        // A wider range goes past the narrower ones it would cross.
        let wide = reserve(
            25,
            &[
                first,
                Ports {
                    first: 41_030,
                    count: 1,
                },
            ],
            all_free,
        )
        .unwrap();
        assert_eq!(wide.first, 41_040);
        // A port something listens on is passed over.
        let busy = reserve(10, &[], |port| port != 41_003).unwrap();
        assert_eq!(busy.first, 41_010);
        assert_eq!(
            Ports {
                first: 41_000,
                count: 1
            }
            .label(),
            "41000"
        );
    }

    #[test]
    fn none_is_left_at_the_end() {
        let everything = Ports {
            first: FIRST_PORT,
            count: LAST_PORT - FIRST_PORT + 1,
        };
        assert_eq!(reserve(10, &[everything], |_| true), None);
        assert_eq!(reserve(10, &[], |_| false), None);
    }

    #[test]
    fn the_session_gets_the_first_port() {
        let env = Ports {
            first: 41_020,
            count: 10,
        }
        .environment();
        assert!(env.contains(&("PORT".into(), "41020".into())));
        assert!(env.contains(&("MIRADOR_PORT_COUNT".into(), "10".into())));
    }
}
