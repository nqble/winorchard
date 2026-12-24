//! Commands the window can call. Their TypeScript side is generated into `ui/bindings.ts` (tauri-specta),
//! so the window calls `commands.listUpdates()` with real types. Grouped by what they do; register new ones below.

pub mod app; // WinOrchard itself: its data folder and its problems
pub mod background; // running in the notification area, and Quit
pub mod developer; // Settings > Developer (shown by "Developer mode")
pub mod icons; // app icons for the lists
pub mod packages; // updates, search and details
pub mod queue; // updating and installing, one app at a time
pub mod system; // the System tab (Topgrade)
pub mod uninstall; // what to know before uninstalling

pub fn builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            packages::list_updates,
            packages::cached_updates,
            packages::installed_apps,
            packages::search_packages,
            packages::package_details,
            developer::developer_configure,
            developer::developer_log,
            developer::developer_open_log,
            developer::developer_clear_cache,
            developer::developer_admin_prompt,
            icons::installed_icons,
            app::open_data_folder,
            app::log_problem,
            app::write_problem_report,
            system::topgrade_available,
            system::topgrade_steps,
            system::preview_tool,
            system::update_tools,
            system::tool_runs,
            system::tool_log,
            system::stop_after_tool,
            system::end_tool,
            system::clear_tool_runs,
            uninstall::uninstall_facts,
            uninstall::is_app_open,
            uninstall::open_windows_apps,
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
            crate::topgrade::runs::ToolRunsChanged,
            crate::topgrade::runs::ToolPrinted,
            crate::background::QuitRequested
        ])
}
