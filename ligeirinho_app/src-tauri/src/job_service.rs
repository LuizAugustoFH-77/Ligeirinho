use crate::{app_state, downloader, torrent};
use log::{info, warn};
use std::path::Path;
use tauri::AppHandle;
use url::Url;

#[derive(Debug, Clone, serde::Serialize)]
pub struct DestinationInspection {
    pub destination: String,
    pub file_exists: bool,
    pub duplicate_source: bool,
    pub duplicate_destination: bool,
    pub creates_torrent_subdir: bool,
}

fn is_torrent_source(source: &str) -> bool {
    if source.starts_with("magnet:") {
        return true;
    }

    if source.starts_with("http://") || source.starts_with("https://") {
        return Url::parse(source)
            .ok()
            .map(|url| url.path().to_ascii_lowercase().ends_with(".torrent"))
            .unwrap_or(false);
    }

    source.to_ascii_lowercase().ends_with(".torrent")
}

fn resolve_enqueue_choice(
    explicit_enqueue: Option<bool>,
    default_enqueue: bool,
    running_jobs: u64,
    max_jobs: u64,
) -> bool {
    if running_jobs >= max_jobs {
        return true;
    }

    match explicit_enqueue {
        Some(value) => value,
        None => default_enqueue,
    }
}

fn resolve_destination(source: &str, output_dir: &str, filename: &str) -> String {
    if is_torrent_source(source) {
        app_state::resolve_torrent_destination(output_dir, filename)
    } else {
        app_state::resolve_http_destination(output_dir, filename)
    }
}

pub fn validate_destination_available(
    source: &str,
    output_dir: &str,
    filename: &str,
    exclude_job_id: Option<&str>,
) -> Result<String, String> {
    let inspection = inspect_destination(
        source.to_string(),
        output_dir.to_string(),
        filename.to_string(),
        exclude_job_id.map(str::to_string),
    );

    if inspection.duplicate_source {
        return Err("Essa fonte ja esta presente em outro job ativo".to_string());
    }
    if inspection.duplicate_destination {
        return Err("Ja existe outro job ativo usando esse destino".to_string());
    }
    if inspection.file_exists {
        return Err("Ja existe arquivo ou pasta no destino informado".to_string());
    }

    Ok(inspection.destination)
}

pub fn should_enqueue(explicit_enqueue: Option<bool>) -> Result<bool, String> {
    Ok(resolve_enqueue_choice(
        explicit_enqueue,
        app_state::queue_new_jobs_by_default()?,
        app_state::running_jobs_count() as u64,
        app_state::max_concurrent_jobs()?,
    ))
}

pub async fn pump_queue(app_handle: &AppHandle) -> Result<usize, String> {
    let mut started = 0usize;

    loop {
        let running = app_state::running_jobs_count() as u64;
        let max = app_state::max_concurrent_jobs()?;
        if running >= max {
            info!("queue pump paused: running={running}, max={max}");
            break;
        }

        let next = app_state::queued_jobs().into_iter().next();
        let Some(job) = next else {
            break;
        };

        started += 1;
        info!("starting queued job {} ({})", job.id, job.job_type);
        match job.job_type.as_str() {
            "http" => {
                let _ = downloader::resume_download(job.id.clone(), app_handle.clone()).await?;
            }
            "torrent" => {
                let _ = torrent::resume_torrent(job.id.clone(), app_handle.clone()).await?;
            }
            _ => {
                warn!("unknown queued job type for {}", job.id);
                let updated = app_state::update_job(&job.id, |job| {
                    job.queue_state = "failed".to_string();
                    job.state = "error".to_string();
                    job.error = Some("Tipo de job desconhecido na fila".to_string());
                })?;
                app_state::emit_job_update(app_handle, &updated);
            }
        }
    }

    Ok(started)
}

pub async fn on_job_ended(app_handle: &AppHandle, job_id: &str) -> Result<(), String> {
    if let Some(job) = app_state::get_job(job_id) {
        info!("job ended: {} state={} queue_state={}", job.id, job.state, job.queue_state);
        if job.queue_state == "completed" && app_state::should_open_on_complete()? {
            open_destination(&job.destination);
        }

        if job.queue_state == "completed" && app_state::should_auto_clear_finished()? {
            let _ = app_state::remove_job(job_id);
            app_state::emit_job_removed(app_handle, job_id);
        }
    }

    let _ = pump_queue(app_handle).await?;
    Ok(())
}

pub fn open_destination(destination: &str) {
    #[cfg(target_os = "windows")]
    {
        let path = Path::new(destination);
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_file() {
            cmd.arg("/select,").arg(path);
        } else if path.exists() {
            cmd.arg(path);
        } else if let Some(parent) = path.parent() {
            cmd.arg(parent);
        } else {
            cmd.arg(path);
        }
        let _ = cmd.spawn();
    }
}

pub fn open_file_with_default_app(destination: &str) {
    #[cfg(target_os = "windows")]
    {
        let path = Path::new(destination);
        if path.is_file() {
            let _ = std::process::Command::new("cmd")
                .args(["/c", "start", "", destination])
                .spawn();
        } else {
            // fallback: open folder in explorer
            open_destination(destination);
        }
    }
}

pub fn inspect_destination(
    source: String,
    output_dir: String,
    filename: String,
    exclude_job_id: Option<String>,
) -> DestinationInspection {
    let creates_torrent_subdir = is_torrent_source(&source);
    let destination = resolve_destination(&source, &output_dir, &filename);
    let (duplicate_source, duplicate_destination) =
        app_state::detect_conflicts(&source, &destination, exclude_job_id.as_deref());

    DestinationInspection {
        file_exists: Path::new(&destination).exists(),
        destination,
        duplicate_source,
        duplicate_destination,
        creates_torrent_subdir,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_only_real_torrent_sources() {
        assert!(is_torrent_source("magnet:?xt=urn:btih:abc"));
        assert!(is_torrent_source("https://example.com/file.torrent"));
        assert!(is_torrent_source("C:/Downloads/file.torrent"));
        assert!(!is_torrent_source("https://example.com/file.iso"));
    }

    #[test]
    fn http_destinations_do_not_create_torrent_subdirs() {
        let inspection = inspect_destination(
            "https://example.com/file.iso".to_string(),
            "C:/Downloads".to_string(),
            "file.iso".to_string(),
            None,
        );

        assert!(!inspection.creates_torrent_subdir);
        assert!(inspection.destination.ends_with("file.iso"));
    }

    #[test]
    fn explicit_false_overrides_default_queueing_when_capacity_exists() {
        assert!(!resolve_enqueue_choice(Some(false), true, 0, 2));
        assert!(resolve_enqueue_choice(Some(false), true, 2, 2));
        assert!(resolve_enqueue_choice(Some(true), false, 0, 2));
        assert!(resolve_enqueue_choice(None, true, 0, 2));
    }
}
