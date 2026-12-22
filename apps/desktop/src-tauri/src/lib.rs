//! Mirador for Windows and Linux: a Tauri shell around the Rust core (`mirador-ffi`, used as a
//! plain Rust library). The core decides and words everything; this crate turns its views into
//! JSON for the web interface, and owns what only a desktop shell can do: the tray icon, the
//! floating window that replaces the Mac's notch, the global shortcut, the login item.

mod ai_tools;
mod chat;
mod commands;
mod desktop;
mod dictation;
mod dictation_settings;
mod hook;
mod hosted;
mod keys;
mod launching;
mod linear;
mod recap;
mod review;
mod session_naming;
mod session_tasks;
mod shortcut;
mod status_rule;
mod storage;
mod system_accent;
mod tags;
mod task_progress;
mod tray_icon;
mod updates;
mod views;
mod wrap_up;

/// The commands that need the core alone, then `$app`: those that also touch the windows, the
/// updates or the system, which the bench (`bench.rs`) leaves out.
macro_rules! commands {
    ($($app:tt)*) => {
        tauri::generate_handler![
            commands::get_state,
            commands::allow,
            commands::allow_always,
            commands::deny,
            commands::answer_questions,
            commands::workspace_requests,
            commands::workspace_sessions,
            commands::all_workspaces,
            commands::validate_workspace,
            commands::ignore_workspace,
            commands::restore_workspace,
            commands::create_workspace_for_session,
            commands::set_session_one_off,
            commands::keep_folder_one_off,
            commands::remove_one_off_folder,
            commands::one_off_settings,
            commands::set_scratch_folder,
            commands::launch_without_workspace,
            commands::pin_workspace,
            tags::workspace_tags,
            tags::set_workspace_tags,
            tags::rename_tag,
            tags::delete_tag,
            tags::tag_query,
            commands::open_workspace,
            commands::detect_workspaces,
            commands::suggest_project,
            commands::pick_project,
            commands::launch,
            commands::update_settings,
            commands::normalize_shortcut,
            commands::signal_swatches,
            commands::interface_languages,
            commands::currency_menu,
            commands::editors,
            commands::claude_integration,
            commands::connect_claude_code,
            commands::disconnect_claude_code,
            commands::allow_rules,
            commands::remove_allow_rule,
            commands::allow_rule_targets,
            commands::draft_allow_rules,
            commands::add_allow_rules,
            keys::api_keys,
            keys::save_api_key,
            keys::remove_api_key,
            keys::retry_api_key,
            keys::openrouter_models,
            keys::openrouter_models_limit,
            keys::picker_steps,
            ai_tools::ai_tools,
            ai_tools::tool_versions,
            dictation_settings::dictation_setting,
            chat::chat_conversations,
            chat::chat_messages,
            chat::chat_model,
            chat::reply_suggestion,
            chat::reply_suggestion_setting,
            chat::usage_missing_label,
            chat::mark_session_read,
            chat::set_focused_conversation,
            chat::chat_links,
            chat::chat_changes,
            chat::chat_search,
            chat::chat_composer_info,
            chat::chat_files,
            chat::chat_commands,
            chat::compose_chat_message,
            chat::composer_token,
            chat::inspect_attachments,
            chat::save_attachment,
            chat::attachment_preview,
            chat::request_context,
            chat::page_slice,
            chat::overview_order,
            hosted::launch_hosted,
            hosted::session_account_label,
            hosted::hosted_session,
            hosted::send_to_hosted,
            hosted::interrupt_hosted,
            hosted::answer_hosted_dialog,
            hosted::stop_hosted,
            hosted::resume_hosted_in_editor,
            hosted::continue_in_mirador,
            hosted::change_hosted_mode,
            hosted::change_hosted_choice,
            hosted::hosted_full_access_notice,
            launching::launch_editors,
            launching::permission_modes,
            launching::full_access_notice,
            launching::copy_sources,
            launching::copy_by_default,
            launching::copy_settings,
            launching::open_copy_settings,
            launching::copy_commands_to_confirm,
            launching::confirm_copy_commands,
            launching::make_copy_for_task,
            launching::launch_in_copy,
            launching::launch_hosted_in_copy,
            launching::copy_preparation,
            launching::prepare_copy_again,
            launching::discard_copy,
            launching::open_copy_log,
            launching::workspace_copies,
            launching::open_copy,
            launching::integrate_copy,
            launching::remove_copy,
            launching::expect_linear_session,
            launching::forget_linear_launch,
            launching::linear_launched,
            launching::linear_agent_tools,
            dictation::dictation_setup,
            dictation::dictation_start,
            dictation::dictation_level,
            dictation::dictation_stop,
            dictation::dictation_cancel,
            dictation::dictation_review,
            dictation::dictation_insert,
            dictation::dictation_append,
            dictation::dictation_replace,
            session_naming::rename_session,
            session_naming::set_session_pinned,
            session_tasks::chat_tasks,
            session_tasks::chat_task_content,
            session_tasks::chat_tasks_at_work,
            task_progress::session_tasks,
            status_rule::status_rule,
            status_rule::install_claude_rules,
            status_rule::remove_claude_rules,
            status_rule::uninstall_view,
            recap::recap,
            recap::refresh_recap,
            wrap_up::validations,
            wrap_up::set_validated,
            wrap_up::validation_reply_draft,
            wrap_up::work_left,
            wrap_up::pull_requests,
            wrap_up::merge_pull_request,
            wrap_up::remove_merged_copy,
            wrap_up::queued_tasks,
            wrap_up::proposed_tasks,
            wrap_up::queue_task,
            wrap_up::edit_queued_task,
            wrap_up::move_queued_task,
            wrap_up::remove_queued_task,
            wrap_up::launch_queued_task,
            wrap_up::alerts,
            wrap_up::dismiss_alert,
            wrap_up::wrapup_writes_issues,
            wrap_up::linear_draft_from_validation,
            wrap_up::linear_draft_from_alert,
            review::review_sheet,
            review::review_summary,
            review::open_session_file,
            review::review_comments_message,
            review::review_writes_issues,
            review::review_issue_draft,
            review::session_publication,
            review::copy_pull_request,
            review::publish_choices,
            review::publish_text_request,
            review::publish_copy,
            review::publish_progress,
            review::cancel_publish,
            linear::linear_page,
            linear::refresh_linear,
            linear::load_more_linear,
            linear::move_linear_issue,
            linear::linear_issue_detail,
            linear::linear_issue_choices,
            linear::set_linear_priority,
            linear::assign_linear_issue,
            linear::linear_issue_task,
            linear::linear_new_issue_choices,
            linear::linear_new_issue_projects,
            linear::create_linear_issue,
            linear::save_linear_key,
            linear::remove_linear_key,
            linear::linear_workspace_settings,
            linear::set_linear_workspace_settings,
            $($app)*
        ]
    };
}

#[cfg(feature = "bench")]
pub mod bench;

use desktop::Mirador;
use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;

pub fn run() {
    let (mirador, changes) = Mirador::start();
    let started_in_background = std::env::args().any(|arg| arg == desktop::BACKGROUND_ARG);

    tauri::Builder::default()
        // First: a second launch brings the running Mirador's window up instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            desktop::show_main(app);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        desktop::on_shortcut(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![desktop::BACKGROUND_ARG]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(mirador)
        .manage(updates::Updates::default())
        .manage(dictation::Microphone::default())
        .setup(move |app| {
            let handle = app.handle().clone();
            desktop::build_tray(&handle)?;
            desktop::spawn_refresher(handle.clone(), changes);
            updates::spawn_hourly_check(handle.clone());
            // The versions of the AI tools, read in the background: a dot on « Réglages » says
            // that a newer one waits.
            if let Some(core) = &handle.state::<Mirador>().core {
                core.follow_tool_updates();
            }
            // « Couleur d'accent du système »: read now, then as it changes.
            system_accent::refresh(&handle);
            system_accent::watch(&handle);
            handle.state::<Mirador>().request_refresh();
            if !started_in_background {
                desktop::show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if window.label() == desktop::MAIN {
                    desktop::close_main(window);
                } else {
                    let _ = window.hide();
                }
            }
            // Back to the front: the system's accent may have changed meanwhile.
            if let WindowEvent::Focused(true) = event {
                system_accent::refresh(window.app_handle());
                // Here rather than in `show_main`: the taskbar brings a minimized window back.
                if window.label() == desktop::MAIN {
                    linear::window_open(window.app_handle(), true);
                }
            }
        })
        .invoke_handler(commands![
            commands::open_in_editor,
            commands::reveal_folder,
            commands::open_session,
            commands::show_main,
            commands::quit,
            commands::hide_float,
            commands::fit_float,
            commands::refresh,
            chat::open_link,
            status_rule::uninstall,
            storage::clear_chat_images,
            storage::clear_webview_cache,
            storage::storage_report,
            updates::update_status,
            updates::check_for_update,
            updates::install_update,
            ai_tools::check_tool_updates,
            ai_tools::update_tool,
        ])
        .build(tauri::generate_context!())
        .expect("Mirador could not run")
        .run(|app, event| {
            // The sessions Mirador runs (Sessions sans éditeur): the kept ones go on (Linux),
            // the others end with it.
            if let RunEvent::Exit = event {
                hosted::on_quit(app);
            }
        });
}
