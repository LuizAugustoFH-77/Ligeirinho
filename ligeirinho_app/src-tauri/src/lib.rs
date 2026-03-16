mod app_state;
mod downloader;
mod job_service;
mod scanner;
mod torrent;
#[cfg(test)]
mod smoke_tests;

use app_state::{AppSettings, AppSnapshot, PersistedJob};
use job_service::DestinationInspection;

#[tauri::command]
fn list_jobs() -> Result<AppSnapshot, String> {
    app_state::snapshot()
}

#[tauri::command]
fn save_settings(settings: AppSettings) -> Result<AppSettings, String> {
    app_state::save_settings(settings)
}

#[tauri::command]
fn set_default_download_dir(path: String) -> Result<AppSettings, String> {
    app_state::set_default_download_dir(path)
}

#[tauri::command]
fn clear_completed_jobs() -> Result<usize, String> {
    app_state::clear_completed_jobs()
}

#[tauri::command]
async fn process_queue(app_handle: tauri::AppHandle) -> Result<usize, String> {
    job_service::pump_queue(&app_handle).await
}

#[tauri::command]
fn inspect_destination(
    source: String,
    output_dir: String,
    filename: String,
    exclude_job_id: Option<String>,
) -> Result<DestinationInspection, String> {
    Ok(job_service::inspect_destination(
        source,
        output_dir,
        filename,
        exclude_job_id,
    ))
}

#[tauri::command]
async fn retry_job(job_id: String, app_handle: tauri::AppHandle) -> Result<PersistedJob, String> {
    let job = app_state::get_job(&job_id).ok_or_else(|| format!("Job {job_id} nao encontrado"))?;
    match job.job_type.as_str() {
        "http" => downloader::resume_download(job_id, app_handle).await,
        "torrent" => torrent::resume_torrent(job_id, app_handle).await,
        _ => Err("Tipo de job desconhecido".to_string()),
    }
}

#[tauri::command]
fn open_job_folder(job_id: String) -> Result<(), String> {
    if let Some(job) = app_state::get_job(&job_id) {
        job_service::open_destination(&job.destination);
        Ok(())
    } else {
        Err(format!("Job {} not found", job_id))
    }
}

#[tauri::command]
fn open_job_file(job_id: String) -> Result<(), String> {
    if let Some(job) = app_state::get_job(&job_id) {
        job_service::open_file_with_default_app(&job.destination);
        Ok(())
    } else {
        Err(format!("Job {} not found", job_id))
    }
}

#[tauri::command]
fn remove_job_entry(job_id: String, app_handle: tauri::AppHandle) -> Result<(), String> {
    app_state::remove_job(&job_id)?;
    app_state::emit_job_removed(&app_handle, &job_id);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_jobs,
            save_settings,
            set_default_download_dir,
            clear_completed_jobs,
            process_queue,
            inspect_destination,
            retry_job,
            open_job_folder,
            open_job_file,
            remove_job_entry,
            downloader::start_download,
            downloader::pause_download,
            downloader::cancel_download,
            downloader::resume_download,
            torrent::start_torrent,
            torrent::pause_torrent,
            torrent::resume_torrent,
            torrent::cancel_torrent,
            scanner::scan_source
        ])
        .setup(|app| {
            app_state::init(&app.handle())?;

            app.handle().plugin(
                tauri_plugin_log::Builder::default()
                    .level(log::LevelFilter::Info)
                    .build(),
            )?;
            app.handle().plugin(tauri_plugin_clipboard_manager::init())?;
            app.handle().plugin(tauri_plugin_dialog::init())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
