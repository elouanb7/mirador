//! « Désinstaller Mirador » (Réglages › Général), as Swift and the Tauri shell see it: what
//! Mirador left in Claude Code's files, in words, and taking it out on the user's confirmation.
//! The work is in `mirador_core::uninstall`; the shell then turns off its login item and quits.

use super::{CoreError, MiradorCore, failed};
use mirador_core::{paths, uninstall};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UninstallView {
    /// What « Désinstaller » takes out, one sentence each; empty when Mirador left nothing.
    pub items: Vec<String>,
    /// What stays (« Toujours autorisé », the data folder, the keys), and what is left to do.
    pub note: String,
    /// A file that cannot be read, in a sentence: nothing is written there.
    pub unreadable: Vec<String>,
}

#[uniffi::export]
impl MiradorCore {
    /// What « Désinstaller » would take out. Reads Claude Code's files.
    pub fn uninstall_view(&self) -> UninstallView {
        let settings_path = paths::claude_user_settings();
        let memory_path = paths::claude_user_memory();
        let found = uninstall::footprint(&settings_path, &memory_path);
        let launch_at_login = self
            .handle
            .app_settings()
            .is_ok_and(|settings| settings.launch_at_login);
        UninstallView {
            items: found.items(&settings_path, &memory_path, launch_at_login),
            note: uninstall::what_stays(&paths::data_dir()),
            unreadable: found.unreadable,
        }
    }

    /// « Désinstaller » : takes Mirador's hooks, status line and rules out of Claude Code's
    /// files (each copied first) and turns « Ouvrir Mirador à la connexion » off; the shell
    /// unregisters its login item, then quits. Call it only on the user's confirmation. An
    /// error names each file left as it was: the shell shows it and does not quit.
    pub fn uninstall(&self) -> Result<(), CoreError> {
        let errors = uninstall::remove_all(
            &paths::claude_user_settings(),
            &paths::claude_user_memory(),
            mirador_core::util::now_ms(),
        );
        if let Ok(mut settings) = self.handle.app_settings()
            && settings.launch_at_login
        {
            settings.launch_at_login = false;
            let _ = self.handle.update_app_settings(settings);
        }
        self.handle.notify_change();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(failed(errors.join("\n")))
        }
    }
}
