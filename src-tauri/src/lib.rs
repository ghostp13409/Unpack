pub mod ai;
pub mod apply;
pub mod cli;
pub mod commands;
pub mod db;
pub mod desk;
pub mod files;
pub mod folders;
pub mod headless;
pub mod ingest;
pub mod mcp;
pub mod models;
pub mod open_in;
pub mod profile;
pub mod ranking;
pub mod record;
pub mod record_view;
pub mod repo;
pub mod secrets;
pub mod settings;

/// The app identifier; must match `tauri.conf.json` (a test checks it).
pub const IDENTIFIER: &str = "app.unpack.desktop";

use commands::AppState;
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before any thread starts: everything this program starts (claude, node tools, git, Herdr) inherits it.
    #[cfg(unix)]
    if let Some(path) = folders::with_tool_folders(std::env::var_os("PATH").as_deref(), std::env::var_os("HOME").as_deref().map(std::path::Path::new)) {
        // SAFETY: nothing else is running yet, so nothing reads the environment while it changes.
        unsafe { std::env::set_var("PATH", path) };
    }
    let context = tauri::generate_context!();
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--mcp") {
        std::process::exit(mcp::serve_stdio());
    }
    if args.get(1).map(String::as_str) == Some("--mcp-desk") {
        std::process::exit(desk::mcp_desk::serve_stdio());
    }
    if let Some(code) = headless::maybe_run(&args) {
        std::process::exit(code);
    }
    record::session::IS_APP.store(true, std::sync::atomic::Ordering::Relaxed);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // Serves the bytes of a file the owner opened (images, video, audio, PDF) by a random token; see files.rs.
        .register_asynchronous_uri_scheme_protocol("unpackfile", |_ctx, request, responder| {
            let path = request.uri().path().to_string();
            let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
            let head = request.method() == tauri::http::Method::HEAD;
            tauri::async_runtime::spawn_blocking(move || responder.respond(files::serve(&path, range.as_deref(), head)));
        })
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            // The same folder the console command uses (UNPACK_DATA_DIR, the pointer file, then the default); see folders.rs.
            let data_dir = folders::data_dir();
            std::fs::create_dir_all(&data_dir)?;
            let conn = db::open(&data_dir.join("tasks.db"))?;
            // Per-capture PDF copies live here; anything left from a crash goes now.
            let _ = std::fs::remove_dir_all(data_dir.join("tmp"));
            let status = Mutex::new(settings::load_status(&conn));
            app.manage(AppState { db: Mutex::new(conn), data_dir: data_dir.clone(), status });
            app.manage(desk::host::DeskHost::default());
            app.manage(desk::listen::Handle::default());
            desk::poll::spawn(app.handle().clone(), data_dir);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_tasks,
            commands::get_task_detail,
            commands::create_task,
            commands::update_task,
            commands::add_note,
            commands::delete_note,
            commands::list_categories,
            commands::up_next,
            commands::start_capture,
            commands::apply_capture,
            commands::discard_capture,
            commands::list_captures,
            commands::undo_change,
            commands::get_settings,
            commands::save_settings,
            commands::set_api_key,
            commands::clear_api_key,
            commands::test_connection,
            commands::probe_provider,
            commands::open_data_folder,
            commands::open_external,
            open_in::cmd::open_in,
            record_view::cmd::record_home,
            record_view::cmd::record_task,
            record_view::cmd::record_answer,
            record_view::cmd::record_seen,
            record_view::cmd::draft_decide,
            record_view::cmd::question_explain,
            record_view::cmd::needs_dismiss,
            record_view::cmd::record_session,
            record_view::cmd::record_search,
            record_view::cmd::achievements_list,
            record_view::cmd::achievement_save,
            record_view::cmd::achievement_decide,
            record_view::cmd::goal_decide,
            record_view::cmd::goal_set_state,
            record_view::cmd::suggestion_decide,
            record_view::cmd::read_file,
            record_view::cmd::record_tell,
            record_view::cmd::record_overview,
            record_view::cmd::record_archive,
            record_view::cmd::record_hold,
            record_view::cmd::guide_tick,
            record_view::cmd::task_switch_account,
            record_view::cmd::sessions_switch_all,
            record_view::cmd::session_screen,
            record_view::cmd::session_reply,
            desk::commands::desk_list,
            desk::commands::desk_create,
            desk::commands::desk_rename,
            desk::commands::desk_close,
            desk::commands::desk_history,
            desk::commands::desk_event_full,
            desk::commands::desk_send,
            desk::commands::desk_stop,
            desk::commands::desk_set_account,
            desk::commands::desk_permission,
            desk::commands::desk_seen,
            desk::commands::desk_terminal,
            desk::listen::listener_list,
            desk::listen::listener_save,
            desk::listen::listener_delete,
            desk::listen::listener_decide,
            desk::listen::listener_check,
            desk::schedules::schedule_list,
            desk::schedules::schedule_save,
            desk::schedules::schedule_delete,
            desk::schedules::schedule_decide,
            desk::schedules::schedule_run,
            record::import::cmd::herdr_import_list,
            record::import::cmd::herdr_import_names,
            record::import::cmd::herdr_import,
            profile::cmd::profile_get,
            profile::cmd::profile_save,
            profile::cmd::terminal_check,
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            // Front desk processes must not outlive the window.
            if let tauri::RunEvent::Exit = event {
                app.state::<desk::host::DeskHost>().kill_all();
            }
        });
}
