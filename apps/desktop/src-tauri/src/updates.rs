//! Mirador's updates on Windows and Linux. Tauri's updater reads `latest.json` on the latest
//! GitHub release (`plugins.updater.endpoints`) and checks the installer against Mirador's key
//! (`plugins.updater.pubkey`) before running it. With Réglages › « Mises à jour automatiques »,
//! it looks at launch then every hour; a newer version downloads in the background, then the
//! sidebar, the tray and Réglages offer « Installer et relancer ». It installs on that click only.
//! The Mac has Sparkle (apps/macos). Platform code by nature: each system's installer.

use crate::desktop::{self, Mirador};
use mirador_core::tr;
use serde::Serialize;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Each change of `UpdateStatus`, to both windows.
pub const UPDATE_EVENT: &str = "update-status";
/// The tray's update item: Réglages › Général, at « Mises à jour ».
pub const OPEN_UPDATES_EVENT: &str = "open-updates";

/// The launch check waits for the app to settle; then every hour.
const FIRST_CHECK: Duration = Duration::from_secs(15);
const CHECK_EVERY: Duration = Duration::from_secs(mirador_core::UPDATE_CHECK_INTERVAL_SECS);
/// How often the loop looks at the clock and the setting: a check missed while the computer
/// slept runs a few minutes after it wakes.
const WAKE_EVERY: Duration = Duration::from_secs(5 * 60);

/// What Réglages › « Mises à jour », the sidebar and the tray show.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// This build's version (`tauri.conf.json`).
    pub current: String,
    /// A check is running.
    pub checking: bool,
    /// The version found, downloading.
    pub downloading: Option<String>,
    /// The version downloaded, waiting for « Installer et relancer ».
    pub ready: Option<String>,
    /// « Nouveautés » : that version's notes, on GitHub.
    pub notes_url: Option<String>,
    /// The installer is running.
    pub installing: bool,
    /// The last check asked for found nothing newer.
    pub up_to_date: bool,
    /// Why the last check, download or install failed, in the interface's language.
    pub error: Option<String>,
}

/// The update found and its installer, once downloaded.
struct Downloaded {
    update: Update,
    bytes: Vec<u8>,
}

/// The updater's state in the shell.
#[derive(Default)]
pub struct Updates {
    status: Mutex<UpdateStatus>,
    downloaded: Mutex<Option<Downloaded>>,
}

impl Updates {
    fn status(&self) -> UpdateStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn downloaded(&self) -> MutexGuard<'_, Option<Downloaded>> {
        self.downloaded.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn change(app: &AppHandle, edit: impl FnOnce(&mut UpdateStatus)) {
    let updates = app.state::<Updates>();
    let status = {
        let mut status = updates.status.lock().unwrap_or_else(|e| e.into_inner());
        edit(&mut status);
        status.current = app.package_info().version.to_string();
        status.notes_url = status
            .ready
            .as_deref()
            .map(mirador_core::bug_report::release_notes_url);
        status.clone()
    };
    desktop::show_update_in_tray(app, status.ready.as_deref());
    let _ = app.emit(UPDATE_EVENT, status);
}

/// Reads `latest.json`, then downloads what it found. `asked`: a click, which says « à jour »
/// and the errors too (the hourly check stays quiet when the network is down).
async fn check(app: &AppHandle, asked: bool) {
    let status = app.state::<Updates>().status();
    if status.checking || status.downloading.is_some() || status.installing {
        return;
    }
    if status.ready.is_some() {
        // Already downloaded: nothing to look for.
        return;
    }
    change(app, |s| {
        s.checking = true;
        s.error = None;
        s.up_to_date = false;
    });
    // Windows' installer closes Mirador: the sessions it runs end first, as on a quit.
    let closing = app.clone();
    let found = match app
        .updater_builder()
        .on_before_exit(move || crate::hosted::on_quit(&closing))
        .build()
    {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    let update = match found {
        Ok(Some(update)) => update,
        Ok(None) => {
            change(app, |s| {
                s.checking = false;
                s.up_to_date = asked;
            });
            return;
        }
        Err(error) => {
            change(app, |s| {
                s.checking = false;
                s.error = asked.then(|| tr!("La recherche de mise à jour a échoué : {0}", error));
            });
            return;
        }
    };
    let version = update.version.clone();
    change(app, |s| {
        s.checking = false;
        s.downloading = Some(version.clone());
    });
    match update.download(|_, _| {}, || {}).await {
        Ok(bytes) => {
            *app.state::<Updates>().downloaded() = Some(Downloaded { update, bytes });
            change(app, |s| {
                s.downloading = None;
                s.ready = Some(version);
            });
        }
        Err(error) => change(app, |s| {
            s.downloading = None;
            s.error =
                asked.then(|| tr!("Le téléchargement de la mise à jour a échoué : {0}", error));
        }),
    }
}

/// The launch check, then the hourly one, while the setting is on. The clock's time, not
/// `Instant`: Linux's monotonic clock stops while the computer sleeps.
pub fn spawn_hourly_check(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        let mut last: Option<SystemTime> = None;
        loop {
            let due = last.is_none_or(|at| at.elapsed().map_or(true, |since| since >= CHECK_EVERY));
            if due && automatic(&app) {
                tauri::async_runtime::block_on(check(&app, false));
                last = Some(SystemTime::now());
            }
            std::thread::sleep(WAKE_EVERY);
        }
    });
}

fn automatic(app: &AppHandle) -> bool {
    let mirador = app.state::<Mirador>();
    mirador
        .core
        .as_ref()
        .and_then(|core| core.settings().ok())
        .is_some_and(|settings| settings.check_for_updates)
}

// MARK: Commands

#[tauri::command]
pub fn update_status(app: AppHandle, updates: State<'_, Updates>) -> UpdateStatus {
    let mut status = updates.status();
    status.current = app.package_info().version.to_string();
    status
}

/// « Rechercher une mise à jour… » : looks, and downloads what it finds.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) {
    check(&app, true).await;
}

/// « Installer et relancer » : checks the signature, runs the installer, restarts. Windows'
/// installer closes Mirador itself (`installMode: passive`, a progress bar only); the .deb asks
/// for the system's password.
#[tauri::command]
pub async fn install_update(app: AppHandle) {
    let Some(downloaded) = app.state::<Updates>().downloaded().take() else {
        return;
    };
    change(&app, |s| {
        s.installing = true;
        s.error = None;
    });
    let installed = tauri::async_runtime::spawn_blocking(move || {
        let result = downloaded.update.install(&downloaded.bytes);
        (result, downloaded)
    })
    .await;
    match installed {
        Ok((Ok(()), _)) => {
            // As on a quit: the kept sessions go on (Linux), and come back after the restart.
            crate::hosted::on_quit(&app);
            app.restart();
        }
        Ok((Err(error), downloaded)) => {
            *app.state::<Updates>().downloaded() = Some(downloaded);
            change(&app, |s| {
                s.installing = false;
                s.error = Some(tr!("L’installation a échoué : {0}", error));
            });
        }
        Err(error) => change(&app, |s| {
            s.installing = false;
            s.ready = None;
            s.error = Some(tr!("L’installation a échoué : {0}", error));
        }),
    }
}
