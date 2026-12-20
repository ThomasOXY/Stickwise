#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod artwork;
mod assistant;
mod cloud;
mod commands;
mod dto;
mod edits;
mod jobs;
mod library_cmds;
mod mix_cmds;
mod peer;
mod player_cmds;
mod prefs;
mod sidecar;
mod structure;

fn main() {
    // Started by the assistant's agent as its MCP server: relay to the app.
    if std::env::args().nth(1).as_deref() == Some(assistant::mcp::BRIDGE_ARG) {
        assistant::mcp::run_bridge();
    }
    // rten keeps to the performance cores by default: use the others too,
    // leaving one so playback and the window stay smooth. Nothing runs yet
    // that could read the environment at the same time.
    if std::env::var_os("RTEN_NUM_THREADS").is_none() {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1));
        unsafe { std::env::set_var("RTEN_NUM_THREADS", threads.to_string()) };
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(jobs::Jobs::default())
        .manage(peer::OfferAsk::default())
        .manage(peer::MirrorAsk::default())
        .manage(peer::AutoMirror::default())
        .manage(peer::FingerprintGaps::default())
        .manage(library_cmds::AnalyzeQueue::default())
        .manage(structure::StructureQueue::default())
        .manage(sidecar::ToolsInstall::default())
        .menu(prefs::menu)
        .on_menu_event(|app, e| prefs::on_menu(app, e.id().as_ref()))
        .setup(|app| {
            use tauri::Manager;
            let dir = app.path().app_data_dir()?;
            app.manage(edits::Edits::load(dir.join("cue-edits.json")));
            app.manage(commands::VerifyCache::load(dir.join("verify-cache.json")));
            let lib = library::Library::open(&dir.join("library.sqlite"))?;
            app.manage(library_cmds::LibState(std::sync::Mutex::new(lib)));
            app.manage(mix_cmds::MixState::default());
            app.manage(std::sync::Arc::new(assistant::manager::Assistant::new(&dir)));
            app.manage(peer::start_node(app.handle(), dir.join("peer")));
            app.manage(sidecar::Sidecar::new(dir, app.path().resource_dir().ok()));
            peer::start_fingerprints(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_sticks,
            commands::open_stick,
            commands::cue_summary,
            commands::track_detail,
            commands::verify_stick,
            commands::start_extract,
            commands::cancel_job,
            commands::reveal,
            commands::eject,
            commands::home_dir,
            commands::full_disk_access,
            commands::open_full_disk_settings,
            prefs::prefs_get,
            prefs::prefs_set,
            prefs::open_settings,
            prefs::set_locale,
            prefs::system_languages,
            commands::save_cues,
            commands::revert_cues,
            commands::pending_cues,
            commands::write_cues,
            commands::cue_palette,
            commands::smart_cue,
            commands::smart_cue_apply,
            commands::ai_status,
            commands::ai_analyze,
            library_cmds::library_data,
            library_cmds::library_import,
            library_cmds::library_create_playlist,
            library_cmds::library_rename_playlist,
            library_cmds::library_delete_playlist,
            library_cmds::library_move_playlist,
            library_cmds::library_add_folders,
            sidecar::tools_status,
            sidecar::tools_install,
            library_cmds::library_set_grid,
            library_cmds::library_reset_grid,
            library_cmds::library_analyze,
            library_cmds::library_order_playlists,
            library_cmds::library_set_tracks,
            library_cmds::library_track_detail,
            library_cmds::library_save_cues,
            library_cmds::library_cue_summary,
            library_cmds::library_smart_cue,
            library_cmds::library_smart_cue_apply,
            library_cmds::library_ai_status,
            library_cmds::library_ai_analyze,
            library_cmds::sync_selection,
            library_cmds::sync_plan,
            library_cmds::sync_start,
            library_cmds::engine_status,
            library_cmds::plan_set,
            mix_cmds::mix_load,
            mix_cmds::mix_play,
            mix_cmds::mix_pause,
            mix_cmds::mix_seek,
            mix_cmds::mix_stop,
            mix_cmds::mix_save_transition,
            mix_cmds::mix_curves_for,
            mix_cmds::mix_loop,
            mix_cmds::mix_export,
            structure::structure_analyze,
            structure::structure_pending,
            assistant::manager::assistant_status,
            assistant::manager::assistant_install,
            assistant::manager::assistant_send,
            assistant::manager::assistant_options,
            assistant::manager::assistant_choose,
            assistant::manager::assistant_cancel,
            assistant::manager::assistant_reset,
            assistant::manager::assistant_confirm,
            library_cmds::apply_set_plan,
            library_cmds::set_cue_backups,
            library_cmds::restore_set_cues,
            player_cmds::settings_schema,
            player_cmds::settings_get,
            player_cmds::settings_save,
            player_cmds::settings_write,
            player_cmds::list_disks,
            player_cmds::format_start,
            peer::peer_settings,
            peer::peer_set_music_dir,
            peer::peer_list,
            peer::peer_pair,
            peer::peer_answer,
            peer::peer_unpair,
            peer::peer_ping,
            peer::peer_send,
            peer::peer_answer_offer,
            peer::peer_mirror,
            peer::peer_mirror_answer,
            peer::peer_set_auto_mirror,
            cloud::cloud_status,
            cloud::cloud_login,
            cloud::cloud_logout,
            cloud::cloud_playlist,
            cloud::cloud_set_password,
            cloud::cloud_unshare,
            cloud::cloud_share,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Stickwise");
}
