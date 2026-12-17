//! « Signaler un problème » : the repository's new-issue page, filled with what a report needs
//! (version, build, system) and a frame for the rest. Nothing else of the user's goes in it; the
//! page opens in the browser, and nothing is sent until the user posts it.

use url::Url;

/// Mirador's repository.
pub const REPOSITORY: &str = "https://github.com/elouanb7/mirador";

/// The release notes of every version.
pub fn releases_url() -> String {
    format!("{REPOSITORY}/releases")
}

/// One version's release notes (« 0.3.1 »): the update notice's « Nouveautés ».
pub fn release_notes_url(version: &str) -> String {
    format!("{REPOSITORY}/releases/tag/v{version}")
}

/// The new-issue page, its text in the interface's language. `build` is the app's build (commit
/// and day, « — » when unknown); `system`, as the app reads it (« macOS 26.2 »).
pub fn bug_report_url(version: &str, build: &str, system: &str) -> String {
    let body = format!(
        "**{}** : {version} ({build})\n**{}** : {system}\n\n### {}\n\n\n### {}\n\n\n### {}\n1. \n",
        tr!("Version"),
        tr!("Système"),
        tr!("Ce qui s’est passé"),
        tr!("Ce qui était attendu"),
        tr!("Pour le reproduire"),
    );
    let mut url = Url::parse(&format!("{REPOSITORY}/issues/new")).expect("a valid address");
    url.query_pairs_mut().append_pair("body", &body);
    url.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_carries_version_build_and_system_encoded() {
        let url = bug_report_url("0.2.2", "abc1234 · 2026-12-14", "macOS 26.2");
        assert!(url.starts_with("https://github.com/elouanb7/mirador/issues/new?body="));
        let parsed = Url::parse(&url).unwrap();
        let body = parsed
            .query_pairs()
            .find(|(k, _)| k == "body")
            .unwrap()
            .1
            .into_owned();
        assert!(body.contains("0.2.2 (abc1234 · 2026-12-14)"));
        assert!(body.contains("macOS 26.2"));
        // Encoded: no raw space or line break in the address.
        assert!(!url.contains(' ') && !url.contains('\n'));
    }

    #[test]
    fn the_releases_page_is_the_repository_s() {
        assert_eq!(
            releases_url(),
            "https://github.com/elouanb7/mirador/releases"
        );
    }

    #[test]
    fn a_version_s_notes_are_its_tag_s() {
        assert_eq!(
            release_notes_url("0.3.1"),
            "https://github.com/elouanb7/mirador/releases/tag/v0.3.1"
        );
    }
}
