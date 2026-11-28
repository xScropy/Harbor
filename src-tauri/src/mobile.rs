// The Android entry. Desktop keeps its own `run()` in lib.rs, untouched.
//
// This builder exists because almost nothing in the desktop one survives the
// port: single-instance and window-state compile to empty crates on Android,
// updater and process declare support level "none", and every window call the
// desktop setup makes (show, set_focus, set_position) is a #[cfg(desktop)]
// method in tauri 2. Sharing one builder would mean threading cfg attributes
// through a 400 line function and putting the desktop path at risk on every
// future edit. Two builders keep the desktop path literally unchanged.
//
// What Android gets: the librqbit torrent engine and its localhost stream
// server, the proxy, the LAN web server, settings, the fetch bridge, native
// libmpv playback into the harbor-android plugin's SurfaceView (mpv_android.rs),
// and Chromecast, DLNA, Roku and AirPlay casting. The phone and TV apps share
// this builder; they differ only in the page their window loads.

use tauri_plugin_harbor_android::HarborAndroidExt;

use crate::{
    crash_report, diagnostics, download, ebook_tts, fonts, gamepad, http_fetch, local_lib,
    media_server, mpv, power, proc_mem, settings_store, stream_proxy, streams, stremio_auth,
    subtitle_credentials, temp_prune, torrent_engine, transcode, web_server,
};

// Same command names as desktop's fullscreen.rs, so the player's fullscreen
// toggle works unchanged: immersive mode, locked to landscape while it lasts.
#[tauri::command]
fn window_fullscreen_enter(app: tauri::AppHandle) -> Result<(), String> {
    let android = app.harbor_android();
    android.set_fullscreen(true)?;
    android.set_orientation("landscape")
}

#[tauri::command]
fn window_fullscreen_exit(
    app: tauri::AppHandle,
    restore_position: Option<bool>,
) -> Result<(), String> {
    let _ = restore_position;
    let android = app.harbor_android();
    android.set_fullscreen(false)?;
    android.set_orientation("auto")
}

#[tauri::command]
fn android_enter_pip(app: tauri::AppHandle, width: u32, height: u32) -> Result<(), String> {
    app.harbor_android().enter_pip(width, height)
}

pub fn run() {
    // librqbit speaks rustls, and rustls refuses to work until a process wide
    // crypto provider is installed. Desktop does this too.
    let _ = rustls::crypto::ring::default_provider().install_default();
    std::thread::spawn(temp_prune::sweep_temp);

    let proxy_state = tauri::async_runtime::block_on(stream_proxy::ProxyState::start())
        .unwrap_or_else(|e| {
            eprintln!("[stream-proxy] failed to start: {}", e);
            stream_proxy::ProxyState::placeholder()
        });

    let builder = tauri::Builder::default();
    #[cfg(feature = "music")]
    let builder = if crate::install_features::music_enabled() {
        builder.manage(crate::music::MusicState::new())
    } else {
        builder
    };
    builder
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_harbor_android::init())
        // Calendar reminders and webhooks fall back to this plugin off desktop.
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(proxy_state)
        .manage(mpv::MpvState::new())
        .manage(crate::thumbs::ThumbsState::new())
        .manage(crate::dvr::DvrState::new())
        .manage(crate::identity::IdentityState::default())
        .manage(download::DownloadState::new())
        .setup(|app| {
            if let Err(error) = crash_report::initialize(app.handle()) {
                eprintln!("[harbor::crash-report] initialization failed: {error}");
            }
            torrent_engine::ensure_started_on_setup(app.handle());
            crate::mpv_android::set_app_handle(app.handle());
            #[cfg(feature = "music")]
            if crate::install_features::music_enabled() {
                crate::music::initialize(app.handle()).map_err(std::io::Error::other)?;
            }
            gamepad::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            crate::dlna::lan_ip,
            crate::install_features::install_features,
            window_fullscreen_enter,
            window_fullscreen_exit,
            android_enter_pip,
            crate::save_text_file,
            crate::harbor_take_pending_file,
            crate::harbor_set_webview_memory_low,
            crate::harbor_set_webview_visible,
            crate::harbor_set_context_menu,
            crate::harbor_try_suspend_webview,
            crate::harbor_resume_webview,
            crash_report::take_startup_crash_report,
            settings_store::settings_read,
            settings_store::settings_write,
            settings_store::secrets_read,
            settings_store::secrets_write,
            media_server::media_server_request,
            http_fetch::harbor_fetch,
            http_fetch::harbor_upload,
            subtitle_credentials::subtitle_credential_bind,
            subtitle_credentials::subtitle_credentials_clear,
            stream_proxy::proxy_register,
            stream_proxy::proxy_unregister,
            stream_proxy::proxy_gc_idle,
            torrent_engine::torrent_engine_status,
            torrent_engine::torrent_engine_set_enabled,
            torrent_engine::torrent_engine_add,
            torrent_engine::torrent_engine_select,
            torrent_engine::torrent_engine_select_set,
            torrent_engine::torrent_engine_stats,
            torrent_engine::torrent_engine_list,
            torrent_engine::torrent_engine_pause,
            torrent_engine::torrent_engine_resume,
            torrent_engine::torrent_engine_remove,
            torrent_engine::torrent_engine_selftest,
            torrent_engine::torrent_engine_restart,
            torrent_engine::torrent_engine_hard_reset,
            torrent_engine::torrent_engine_set_options,
            web_server::web_serve_start,
            web_server::web_serve_stop,
            web_server::web_serve_status,
            web_server::remote_ws_broadcast,
            web_server::remote_ws_client_count,
            streams::streams_run_pipeline,
            streams::streams_parse,
            streams::streams_core_version,
            local_lib::harbor_scan_folder,
            download::download_start,
            download::download_cancel,
            crate::download_files::download_file_info,
            crate::download_files::download_delete_file,
            crate::download_files::download_remove_empty_folder,
            crate::download_files::harbor_download_dir,
            diagnostics::diagnostics_collect,
            diagnostics::diagnostics_cleanup,
            proc_mem::harbor_process_memory,
            temp_prune::temp_usage_bytes,
            temp_prune::temp_clear,
            fonts::install_sub_font,
            fonts::remove_sub_font,
            fonts::list_sub_fonts,
            ebook_tts::ebook_tts_synthesize,
            ebook_tts::ebook_tts_cancel,
            ebook_tts::ebook_tts_voices,
            gamepad::gamepad_list,
            gamepad::gamepad_set_enabled,
            gamepad::gamepad_set_background_input,
            power::power_inhibit,
            stremio_auth::stremio_auth_start,
            transcode::cast_ffmpeg_present,
            crate::cast::cast_discover,
            crate::cast::cast_load,
            crate::cast::cast_play,
            crate::cast::cast_pause,
            crate::cast::cast_seek,
            crate::cast::cast_stop,
            crate::cast::cast_status,
            crate::cast::cast_reload,
            crate::cast::cast_preview,
            crate::cast::cast_volume,
            crate::cast::cast_capabilities,
            crate::subsync::moviehash::compute_moviehash,
            crate::subsync::sync_subtitle,
            crate::subsync::analysis_control::subsync_cancel_session,
            crate::subsync::cache_audio::subsync_prepare_cache_audio,
            crate::subsync::embedded_reference::subsync_embedded_reference,
            crate::subsync::scorer::subsync_score_transform,
            crate::subsync::scorer::subsync_preflight_candidates,
            crate::subsync::torrent_sync::torrent_sync_availability,
            crate::subsync::torrent_sync::torrent_sync_subtitle,
            crate::subsync::torrent_sync::torrent_score_transform,
            crate::subsync::audio_tracks::audio_probe_tracks,
            crate::subsync::fingerprint::compute_chromaprint,
            crate::subsync::asr::asr_transcribe_windows,
            crate::subsync::moonshine::moonshine_model_status,
            crate::subsync::moonshine::moonshine_runtime_install,
            crate::subsync::moonshine::moonshine_model_download,
            crate::subsync::moonshine::moonshine_model_remove,
            crate::subsync::moonshine::moonshine_transcribe_windows,
            crate::subsync::playback_vad::subsync_playback_speech,
            crate::subsync::asr::asr_verify,
            crate::sub_extract::subtitle_extract,
            crate::sub_extract::subtitle_extract_ass,
            crate::shaders::shader_download,
            crate::shaders::shader_dir,
            crate::anime4k::anime4k_download,
            crate::anime4k::anime4k_dir,
            crate::thumbs::thumbs_set_url,
            crate::thumbs::thumbs_spawn_eager,
            crate::thumbs::thumbs_get,
            crate::thumbs::thumbs_prefetch,
            crate::thumbs::thumbs_stop,
            crate::dvr::dvr_start,
            crate::dvr::dvr_stop,
            crate::dvr::dvr_list,
            crate::dvr::dvr_default_dir,
            crate::dvr::dvr_reveal,
            #[cfg(feature = "music")]
            crate::music::music_health,
            #[cfg(feature = "music")]
            crate::music::music_source_candidates,
            #[cfg(feature = "music")]
            crate::music::music_spotify_status,
            #[cfg(feature = "music")]
            crate::music::music_soloist_status,
            #[cfg(feature = "music")]
            crate::music::music_soloist_configure,
            #[cfg(feature = "music")]
            crate::music::music_soloist_start,
            #[cfg(feature = "music")]
            crate::music::music_soloist_stop,
            #[cfg(feature = "music")]
            crate::music::music_soloist_set_engine,
            #[cfg(feature = "music")]
            crate::music::music_spotify_connect,
            #[cfg(feature = "music")]
            crate::music::music_spotify_device_start,
            #[cfg(feature = "music")]
            crate::music::music_spotify_device_poll,
            #[cfg(feature = "music")]
            crate::music::music_spotify_device_cancel,
            #[cfg(feature = "music")]
            crate::music::music_spotify_browse_connect,
            #[cfg(feature = "music")]
            crate::music::music_spotify_disconnect,
            #[cfg(feature = "music")]
            crate::music::music_spotify_devices,
            #[cfg(feature = "music")]
            crate::music::music_spotify_set_device,
            #[cfg(feature = "music")]
            crate::music::music_spotify_device,
            #[cfg(feature = "music")]
            crate::music::music_spotify_library_page,
            #[cfg(feature = "music")]
            crate::music::music_spotify_create_playlist,
            #[cfg(feature = "music")]
            crate::music::music_spotify_add_to_playlist,
            #[cfg(feature = "music")]
            crate::music::music_spotify_remove_from_playlist,
            #[cfg(feature = "music")]
            crate::music::music_spotify_rename_playlist,
            #[cfg(feature = "music")]
            crate::music::music_spotify_set_playlist_cover,
            #[cfg(feature = "music")]
            crate::music::music_lastfm_auth,
            #[cfg(feature = "music")]
            crate::music::music_lastfm_complete_auth,
            #[cfg(feature = "music")]
            crate::music::music_lastfm_status,
            #[cfg(feature = "music")]
            crate::music::run_connector_worker,
            #[cfg(feature = "music")]
            crate::music::music_search,
            #[cfg(feature = "music")]
            crate::music::music_resolve_stream,
            #[cfg(feature = "music")]
            crate::music::music_db_init,
            #[cfg(feature = "music")]
            crate::music::music_track_upsert,
            #[cfg(feature = "music")]
            crate::music::music_track_get,
            #[cfg(feature = "music")]
            crate::music::music_resolve_cached,
            #[cfg(feature = "music")]
            crate::music::music_get_liked,
            #[cfg(feature = "music")]
            crate::music::music_set_liked,
            #[cfg(feature = "music")]
            crate::music::music_get_recents,
            #[cfg(feature = "music")]
            crate::music::music_add_recent,
            #[cfg(feature = "music")]
            crate::music::music_get_queue,
            #[cfg(feature = "music")]
            crate::music::music_set_queue,
            #[cfg(feature = "music")]
            crate::music::music_list_albums,
            #[cfg(feature = "music")]
            crate::music::music_list_artists,
            #[cfg(feature = "music")]
            crate::music::music_list_playlists,
            #[cfg(feature = "music")]
            crate::music::music_create_playlist,
            #[cfg(feature = "music")]
            crate::music::music_add_to_playlist,
            #[cfg(feature = "music")]
            crate::music::music_add_tracks_to_playlist,
            #[cfg(feature = "music")]
            crate::music::music_rename_playlist,
            #[cfg(feature = "music")]
            crate::music::music_delete_playlist,
            #[cfg(feature = "music")]
            crate::music::music_reorder_playlist,
            #[cfg(feature = "music")]
            crate::music::music_remove_from_playlist,
            #[cfg(feature = "music")]
            crate::music::music_play_track,
            #[cfg(feature = "music")]
            crate::music::music_spotify_preload,
            #[cfg(feature = "music")]
            crate::music::music_engine_pause,
            #[cfg(feature = "music")]
            crate::music::music_paused_for_video,
            #[cfg(feature = "music")]
            crate::music::music_resume_after_video,
            #[cfg(feature = "music")]
            crate::music::music_engine_seek,
            #[cfg(feature = "music")]
            crate::music::music_deck_loop,
            #[cfg(feature = "music")]
            crate::music::music_deck_scratch,
            #[cfg(feature = "music")]
            crate::music::music_prewarm_track,
            #[cfg(feature = "music")]
            crate::music::music_scratch_window,
            #[cfg(feature = "music")]
            crate::music::music_scratch_hold,
            #[cfg(feature = "music")]
            crate::music::music_cable_status,
            #[cfg(feature = "music")]
            crate::music::music_cable_create,
            #[cfg(feature = "music")]
            crate::music::music_cable_destroy,
            #[cfg(feature = "music")]
            crate::music::music_deck_play,
            #[cfg(feature = "music")]
            crate::music::music_deck_pause,
            #[cfg(feature = "music")]
            crate::music::music_deck_seek,
            #[cfg(feature = "music")]
            crate::music::music_deck_volume,
            #[cfg(feature = "music")]
            crate::music::music_deck_stop,
            #[cfg(feature = "music")]
            crate::music::music_deck_states,
            #[cfg(feature = "music")]
            crate::music::music_deck_primary,
            #[cfg(feature = "music")]
            crate::music::music_deck_crossfade,
            #[cfg(feature = "music")]
            crate::music::music_deck_crossfade_get,
            #[cfg(feature = "music")]
            crate::music::music_fx_set,
            #[cfg(feature = "music")]
            crate::music::music_fx_clear,
            #[cfg(feature = "music")]
            crate::music::music_fx_get,
            #[cfg(feature = "music")]
            crate::music::music_engine_set_volume,
            #[cfg(feature = "music")]
            crate::music::music_audio_devices,
            #[cfg(feature = "music")]
            crate::music::music_audio_settings_get,
            #[cfg(feature = "music")]
            crate::music::music_audio_meter_set_enabled,
            #[cfg(feature = "music")]
            crate::music::music_audio_meter_snapshot,
            #[cfg(feature = "music")]
            crate::music::music_audio_settings_set,
            #[cfg(feature = "music")]
            crate::music::music_export_filtered,
            #[cfg(feature = "music")]
            crate::music::music_broadcast_targets,
            #[cfg(feature = "music")]
            crate::music::music_broadcast_start,
            #[cfg(feature = "music")]
            crate::music::music_broadcast_stop,
            #[cfg(feature = "music")]
            crate::music::music_broadcast_status,
            #[cfg(feature = "music")]
            crate::music::music_engine_stop,
            #[cfg(feature = "music")]
            crate::music::music_engine_state,
            #[cfg(feature = "music")]
            crate::music::trace::music_playback_diagnostics,
            #[cfg(feature = "music")]
            crate::music::trace::music_playback_startup_timeout,
            #[cfg(feature = "music")]
            crate::music::music_home_rows,
            #[cfg(feature = "music")]
            crate::music::music_browse_connector,
            #[cfg(feature = "music")]
            crate::music::music_library_rows,
            #[cfg(feature = "music")]
            crate::music::music_album_tracks,
            #[cfg(feature = "music")]
            crate::music::music_artist_top,
            #[cfg(feature = "music")]
            crate::music::music_artist_catalog,
            #[cfg(feature = "music")]
            crate::music::music_artist_rows,
            #[cfg(feature = "music")]
            crate::music::music_catalog_playlist_tracks,
            #[cfg(feature = "music")]
            crate::music::music_catalog_playlist_page,
            #[cfg(feature = "music")]
            crate::music::music_import_linked_playlist,
            #[cfg(feature = "music")]
            crate::music::music_sync_linked_playlist,
            #[cfg(feature = "music")]
            crate::music::music_unlink_playlist,
            #[cfg(feature = "music")]
            crate::music::music_station_tracks,
            #[cfg(feature = "music")]
            crate::music::music_search_typed,
            #[cfg(feature = "music")]
            crate::music::music_video_stream,
            #[cfg(feature = "music")]
            crate::music::music_search_videos,
            #[cfg(feature = "music")]
            crate::music::music_search_video_page,
            #[cfg(feature = "music")]
            crate::music::music_video_titles,
            #[cfg(feature = "music")]
            crate::music::music_connections,
            #[cfg(feature = "music")]
            crate::music::music_connect,
            #[cfg(feature = "music")]
            crate::music::music_disconnect,
            #[cfg(feature = "music")]
            crate::music::music_local_scan,
            #[cfg(feature = "music")]
            crate::music::music_local_collection,
            #[cfg(feature = "music")]
            crate::music::music_import_m3u,
            #[cfg(feature = "music")]
            crate::music::music_export_m3u,
            crate::identity::commands::identity_status,
            crate::identity::commands::identity_ensure_pack,
            crate::identity::commands::identity_lookup_batch,
            crate::identity::commands::identity_entry_bundle,
            crate::identity::commands::identity_card_hints,
            crate::identity::commands::identity_window_owners,
            crate::identity::commands::identity_clear_data,
            crate::harbor_lan::harbor_lan_identity,
            crate::harbor_lan::harbor_lan_advertise,
            crate::harbor_lan::harbor_lan_stop_advertise,
            crate::harbor_lan::harbor_lan_discover,
            mpv::mpv_probe,
            mpv::mpv_start,
            mpv::mpv_select_preloaded_tracks,
            mpv::mpv_command,
            mpv::mpv_set_property,
            mpv::mpv_get_property,
            mpv::mpv_get_seekable_ranges,
            mpv::mpv_get_property_list,
            mpv::mpv_vo_passes,
            mpv::mpv_audio_devices,
            mpv::mpv_set_geometry,
            mpv::mpv_force_below,
            mpv::mpv_export_log,
            mpv::mpv_set_hdr_stage,
            mpv::display_hdr_active,
            mpv::mpv_on_pip_changed,
            mpv::mpv_screenshot_data_url,
            mpv::mpv_save_screenshot,
            mpv::mpv_gif_start,
            mpv::mpv_gif_stop,
            mpv::mpv_gif_abort,
            mpv::mpv_clip_save,
            mpv::mpv_sub_add,
            mpv::mpv_sub_remove,
            mpv::sub_download,
            mpv::mpv_stop,
            mpv::mpv_release_media,
            mpv::mpv_restore_media_surface,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                #[cfg(feature = "music")]
                crate::music::shutdown(app_handle);
                crate::thumbs::shutdown(app_handle);
                crate::dvr::shutdown(app_handle);
                stream_proxy::shutdown(app_handle);
                torrent_engine::stop();
                crash_report::mark_clean_exit();
            }
        });
}
