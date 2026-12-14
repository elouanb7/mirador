//! The repository's pages the app opens: « Signaler un problème… », « Notes de version ».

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

/// Mirador's repository.
#[uniffi::export]
pub fn repository_url() -> String {
    bug_report::REPOSITORY.to_string()
}
