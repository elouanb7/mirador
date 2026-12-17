//! The repository's pages the app opens: « Signaler un problème… », « Notes de version »,
//! « Nouveautés ».

use mirador_core::bug_report;

/// The new-issue page, filled with the version, the build and the system
/// (`mirador_core::bug_report::bug_report_url`).
#[uniffi::export]
pub fn bug_report_url(version: String, build: String, system: String) -> String {
    bug_report::bug_report_url(&version, &build, &system)
}

/// The release notes of every version.
#[uniffi::export]
pub fn releases_url() -> String {
    bug_report::releases_url()
}

/// One version's release notes: the update notice's « Nouveautés ».
#[uniffi::export]
pub fn release_notes_url(version: String) -> String {
    bug_report::release_notes_url(&version)
}

/// Mirador's repository.
#[uniffi::export]
pub fn repository_url() -> String {
    bug_report::REPOSITORY.to_string()
}
