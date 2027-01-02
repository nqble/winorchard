//! Commands the window can call. Their TypeScript side is generated into `ui/bindings.ts` (tauri-specta),
//! so the window calls `commands.listUpdates()` with real types. Grouped by what they do; register new ones below.

pub mod ai_access; // Settings > AI apps
pub mod app; // WinOrchard itself: its data folder and its problems
pub mod background; // running in the notification area, and Quit
pub mod developer; // Settings > Developer (shown by "Developer mode")
pub mod icons; // app icons for the lists
pub mod packages; // updates, search and details
pub mod queue; // updating and installing, one app at a time
pub mod tools; // the Tools tab (Topgrade)
pub mod uninstall; // what to know before uninstalling, and what stayed after

pub fn builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            packages::list_updates,
            packages::cached_updates,
            packages::checked_recently,
            packages::installed_apps,
            packages::search_packages,
            packages::package_details,
            developer::developer_configure,
            developer::developer_log,
            developer::developer_open_log,
            developer::developer_clear_cache,
            developer::developer_admin_prompt,
            icons::installed_icons,
            ai_access::ai_access,
            ai_access::set_ai_access,
            app::open_data_folder,
            app::log_problem,
            app::write_problem_report,
            tools::topgrade_available,
            tools::topgrade_steps,
            tools::preview_tool,
            tools::tool_log,
            tools::end_tool,
            uninstall::uninstall_facts,
            uninstall::is_app_open,
            uninstall::open_windows_apps,
            uninstall::left_behind,
            uninstall::keep_leftovers,
            uninstall::remove_leftovers,
            uninstall::undo_leftovers,
            uninstall::show_leftover,
            queue::queue,
            queue::add_to_queue,
            queue::remove_from_queue,
            queue::stop_queue,
            queue::clear_finished,
            queue::interrupted_updates,
            background::report_activity,
            background::set_tray_labels,
            background::quit_app,
        ])
        .events(tauri_specta::collect_events![
            crate::queue::QueueChanged,
            crate::topgrade::logs::ToolPrinted,
            crate::background::QuitRequested
        ])
}
