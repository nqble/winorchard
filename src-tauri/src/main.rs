// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! WinOrchard: entry point. Builds the app and registers the commands the window can call.
//! See docs/ARCHITECTURE.md for how the pieces fit together.

mod app_info;
mod background;
mod commands;
mod debug;
mod elevated;
mod icon_cache;
mod icons;
mod in_use;
mod leftovers;
mod mcp;
mod per_user;
mod pipe;
mod powershell;
mod problem_report;
mod queue;
mod sample;
mod shortcuts;
mod shown;
mod single_instance;
mod topgrade;
mod uninstall;
mod winget;

use tauri::Manager;

fn main() {
    // Started by an AI app: no window, and WinOrchard itself may be open.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == mcp::ARGUMENT)
    {
        return mcp::serve();
    }
    let Some(instance) = single_instance::claim() else {
        return;
    };
    debug::log_crashes();
    debug::log(&format!("{} {} started", app_info::NAME, app_info::VERSION));
    let commands = commands::builder();

    // Development builds keep ui/bindings.ts in step with the Rust commands and types.
    #[cfg(debug_assertions)]
    commands
        .export(
            // The generated file declares helpers it doesn't always use; our strict unused-name checks skip it.
            specta_typescript::Typescript::default().header("// @ts-nocheck"),
            "../ui/bindings.ts",
        )
        .expect("could not write ui/bindings.ts");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(std::sync::Arc::new(queue::Queue::default()))
        .manage(std::sync::Arc::new(topgrade::Topgrade::default()))
        .manage(std::sync::Arc::new(topgrade::logs::ToolLogs::default()))
        .manage(std::sync::Arc::new(leftovers::lists::Leftovers::default()))
        .manage(sample::Sample::default())
        .manage(shown::Shown::default())
        .manage(background::Background::default())
        .on_window_event(background::on_window_event)
        .invoke_handler(commands.invoke_handler())
        .setup(move |app| {
            if let Ok(resources) = app.path().resource_dir() {
                powershell::use_bundled_modules(resources.join("winget"));
            }
            if app.config().plugins.0.contains_key("updater") {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            commands.mount_events(app);
            background::start(app)?;
            instance.show_window_on_signal(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting WinOrchard")
        .run(|_app, event| background::on_run_event(&event));
}
