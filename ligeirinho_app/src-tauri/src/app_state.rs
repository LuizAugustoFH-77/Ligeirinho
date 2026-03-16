use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

static APP_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static JOB_COUNTER: AtomicU64 = AtomicU64::new(1);

lazy_static! {
    static ref JOBS: Mutex<HashMap<String, PersistedJob>> = Mutex::new(HashMap::new());
    static ref SETTINGS: Mutex<Option<AppSettings>> = Mutex::new(None);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub default_download_dir: String,
    pub default_connections: u64,
    pub max_concurrent_jobs: u64,
    pub queue_new_jobs_by_default: bool,
    pub open_on_complete: bool,
    pub keep_seeding: bool,
    pub auto_clear_finished: bool,
    pub clipboard_monitoring: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
}

fn default_theme() -> String {
    "system".to_string()
}

fn valid_theme(theme: &str) -> bool {
    matches!(theme, "light" | "dark" | "system")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedJob {
    pub id: String,
    pub job_type: String,
    pub source: String,
    pub name: String,
    pub destination: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub upload_speed: f64,
    pub download_speed: f64,
    pub peers: u32,
    pub progress_pct: f64,
    pub state: String,
    #[serde(default = "default_queue_state_running")]
    pub queue_state: String,
    pub supports_ranges: bool,
    pub connections: u64,
    pub created_at: u64,
    pub updated_at: u64,
    pub error: Option<String>,
    pub torrent_id: Option<usize>,
    pub status_detail: Option<String>,
    #[serde(default)]
    pub download_speed_5s: f64,
    #[serde(default)]
    pub download_speed_30s: f64,
    #[serde(default)]
    pub upload_speed_5s: f64,
    #[serde(default)]
    pub upload_speed_30s: f64,
    #[serde(default)]
    pub peak_download_speed: f64,
    #[serde(default)]
    pub peak_upload_speed: f64,
    #[serde(default)]
    pub eta_seconds: Option<u64>,
    #[serde(default)]
    pub queued_peers: u32,
    #[serde(default)]
    pub connecting_peers: u32,
    #[serde(default)]
    pub seen_peers: u32,
    #[serde(default)]
    pub dead_peers: u32,
    #[serde(default)]
    pub not_needed_peers: u32,
    #[serde(default)]
    pub steals: u32,
    #[serde(default)]
    pub metadata_resolved: bool,
    #[serde(default)]
    pub metadata_acquired_at: Option<u64>,
    #[serde(default)]
    pub first_payload_at: Option<u64>,
    #[serde(default)]
    pub time_to_metadata_ms: Option<u64>,
    #[serde(default)]
    pub time_to_first_payload_ms: Option<u64>,
    #[serde(default)]
    pub average_piece_download_ms: Option<u64>,
    #[serde(default)]
    pub bootstrap_phase: Option<String>,
    #[serde(default)]
    pub active_peer_ratio_pct: Option<f64>,
    #[serde(default)]
    pub diagnostic_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppSnapshot {
    pub jobs: Vec<PersistedJob>,
    pub settings: AppSettings,
}

fn default_queue_state_running() -> String {
    "running".to_string()
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn app_data_dir() -> Result<&'static PathBuf, String> {
    APP_DATA_DIR
        .get()
        .ok_or_else(|| "Diretorio do app nao inicializado".to_string())
}

fn jobs_file() -> Result<PathBuf, String> {
    Ok(app_data_dir()?.join("jobs.json"))
}

fn settings_file() -> Result<PathBuf, String> {
    Ok(app_data_dir()?.join("settings.json"))
}

pub fn torrent_session_dir() -> Result<PathBuf, String> {
    Ok(app_data_dir()?.join("torrent-session"))
}

pub fn download_state_file(job_id: &str) -> Result<PathBuf, String> {
    Ok(app_data_dir()?
        .join("http-state")
        .join(format!("{job_id}.json")))
}

fn ensure_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path)
        .map_err(|e| format!("Falha criando diretorio {}: {}", path.display(), e))
}

fn default_download_dir(app: &AppHandle) -> Result<String, String> {
    app.path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| format!("Falha resolvendo pasta padrao de download: {}", e))
}

fn default_settings(app: &AppHandle) -> Result<AppSettings, String> {
    Ok(AppSettings {
        default_download_dir: default_download_dir(app)?,
        default_connections: 8,
        max_concurrent_jobs: 2,
        queue_new_jobs_by_default: false,
        open_on_complete: false,
        keep_seeding: true,
        auto_clear_finished: false,
        clipboard_monitoring: true,
        theme: default_theme(),
    })
}

fn normalize_settings(
    mut settings: AppSettings,
    fallback_download_dir: Option<&str>,
) -> Result<AppSettings, String> {
    settings.default_download_dir = settings.default_download_dir.trim().to_string();
    if settings.default_download_dir.is_empty() {
        settings.default_download_dir = fallback_download_dir
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty())
            .ok_or_else(|| "Pasta padrao de download nao pode ficar vazia".to_string())?;
    }

    settings.default_connections = settings.default_connections.max(1);
    settings.max_concurrent_jobs = settings.max_concurrent_jobs.max(1);
    if !valid_theme(&settings.theme) {
        settings.theme = default_theme();
    }

    Ok(settings)
}

fn terminal_queue_state(queue_state: &str) -> bool {
    matches!(queue_state, "completed" | "failed" | "canceled")
}

fn is_effectively_completed(job: &PersistedJob) -> bool {
    if matches!(job.queue_state.as_str(), "failed" | "canceled") {
        return false;
    }

    if matches!(job.state.as_str(), "error" | "canceled") {
        return false;
    }

    if matches!(job.queue_state.as_str(), "completed") {
        return true;
    }

    if matches!(job.state.as_str(), "finished" | "seeding") {
        return true;
    }

    job.total_bytes > 0 && (job.downloaded_bytes >= job.total_bytes || job.progress_pct >= 100.0)
}

fn normalize_loaded_job(job: &mut PersistedJob) {
    if job.queue_state.is_empty() {
        job.queue_state = if job.state == "finished" {
            "completed".to_string()
        } else if job.state == "error" {
            "failed".to_string()
        } else if job.state == "canceled" {
            "canceled".to_string()
        } else {
            "running".to_string()
        };
    }

    if is_effectively_completed(job) {
        job.queue_state = "completed".to_string();
        job.state = "finished".to_string();
        job.download_speed = 0.0;
        job.upload_speed = 0.0;
        job.download_speed_5s = 0.0;
        job.download_speed_30s = 0.0;
        job.upload_speed_5s = 0.0;
        job.upload_speed_30s = 0.0;
        job.eta_seconds = None;
        if job.total_bytes > 0 {
            job.downloaded_bytes = job.total_bytes;
            job.progress_pct = 100.0;
        }
        if job.status_detail.is_none() {
            job.status_detail = Some("Download concluido".to_string());
        }
    } else if job.queue_state == "queued" {
        job.state = "queued".to_string();
    } else if !terminal_queue_state(&job.queue_state) && job.queue_state != "paused" {
        job.queue_state = "paused".to_string();
        job.state = "paused".to_string();
        job.download_speed = 0.0;
        job.upload_speed = 0.0;
        job.download_speed_5s = 0.0;
        job.download_speed_30s = 0.0;
        job.upload_speed_5s = 0.0;
        job.upload_speed_30s = 0.0;
        job.eta_seconds = None;
        job.status_detail = Some("Restaurado apos reinicio".to_string());
    }

    job.updated_at = now_millis();
}

fn write_settings_to_disk(settings: &AppSettings) -> Result<(), String> {
    let path = settings_file()?;
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("Falha salvando configuracoes: {}", e))
}

fn write_jobs_to_disk(jobs: &HashMap<String, PersistedJob>) -> Result<(), String> {
    let path = jobs_file()?;
    let mut list = jobs.values().cloned().collect::<Vec<_>>();
    list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("Falha salvando jobs: {}", e))
}

pub fn init(app: &AppHandle) -> Result<(), String> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("Falha resolvendo dados locais do app: {}", e))?;

    let _ = APP_DATA_DIR.set(root.clone());
    ensure_dir(&root)?;
    ensure_dir(&root.join("http-state"))?;
    ensure_dir(&root.join("torrent-session"))?;

    let fallback_download_dir = default_download_dir(app)?;

    let loaded_settings = match settings_file() {
        Ok(path) if path.exists() => {
            let raw = fs::read_to_string(&path)
                .map_err(|e| format!("Falha lendo settings.json: {}", e))?;
            serde_json::from_str::<AppSettings>(&raw)
                .map_err(|e| format!("settings.json invalido: {}", e))?
        }
        _ => default_settings(app)?,
    };
    let loaded_settings = normalize_settings(loaded_settings, Some(&fallback_download_dir))?;

    {
        let mut settings = SETTINGS.lock().unwrap();
        *settings = Some(loaded_settings.clone());
    }
    write_settings_to_disk(&loaded_settings)?;

    let loaded_jobs = match jobs_file() {
        Ok(path) if path.exists() => {
            let raw =
                fs::read_to_string(&path).map_err(|e| format!("Falha lendo jobs.json: {}", e))?;
            serde_json::from_str::<Vec<PersistedJob>>(&raw)
                .map_err(|e| format!("jobs.json invalido: {}", e))?
        }
        _ => Vec::new(),
    };

    {
        let mut jobs = JOBS.lock().unwrap();
        jobs.clear();
        for mut job in loaded_jobs {
            normalize_loaded_job(&mut job);
            jobs.insert(job.id.clone(), job);
        }
        write_jobs_to_disk(&jobs)?;
    }

    Ok(())
}

pub fn settings() -> Result<AppSettings, String> {
    SETTINGS
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Configuracoes nao inicializadas".to_string())
}

pub fn save_settings(next: AppSettings) -> Result<AppSettings, String> {
    let next = normalize_settings(next, None)?;
    {
        let mut settings = SETTINGS.lock().unwrap();
        *settings = Some(next.clone());
    }
    write_settings_to_disk(&next)?;
    Ok(next)
}

pub fn set_default_download_dir(path: String) -> Result<AppSettings, String> {
    let mut next = settings()?;
    next.default_download_dir = path.trim().to_string();
    save_settings(next)
}

pub fn resolve_download_dir(explicit: Option<String>) -> Result<String, String> {
    let resolved = match explicit {
        Some(path) if !path.trim().is_empty() => path.trim().to_string(),
        _ => settings()?.default_download_dir.trim().to_string(),
    };

    if resolved.is_empty() {
        return Err("Pasta de download nao configurada".to_string());
    }

    Ok(resolved)
}

pub fn sanitize_path_component(value: &str) -> String {
    let sanitized = value
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect::<String>();

    sanitized
        .trim()
        .trim_matches('.')
        .chars()
        .take(120)
        .collect::<String>()
}

pub fn normalize_http_filename(filename: &str) -> String {
    let normalized = sanitize_path_component(filename);
    if normalized.is_empty() {
        "download.bin".to_string()
    } else {
        normalized
    }
}

pub fn resolve_http_destination(base_dir: &str, filename: &str) -> String {
    Path::new(base_dir)
        .join(normalize_http_filename(filename))
        .to_string_lossy()
        .to_string()
}

pub fn resolve_torrent_destination(base_dir: &str, torrent_name: &str) -> String {
    let folder_name = sanitize_path_component(torrent_name);
    let folder_name = if folder_name.is_empty() {
        "Torrent".to_string()
    } else {
        folder_name
    };

    Path::new(base_dir)
        .join(folder_name)
        .to_string_lossy()
        .to_string()
}

pub fn default_connections() -> Result<u64, String> {
    Ok(settings()?.default_connections.max(1))
}

pub fn max_concurrent_jobs() -> Result<u64, String> {
    Ok(settings()?.max_concurrent_jobs.max(1))
}

pub fn queue_new_jobs_by_default() -> Result<bool, String> {
    Ok(settings()?.queue_new_jobs_by_default)
}

pub fn should_keep_seeding() -> Result<bool, String> {
    Ok(settings()?.keep_seeding)
}

pub fn should_open_on_complete() -> Result<bool, String> {
    Ok(settings()?.open_on_complete)
}

pub fn should_auto_clear_finished() -> Result<bool, String> {
    Ok(settings()?.auto_clear_finished)
}

pub fn next_job_id(prefix: &str) -> String {
    let counter = JOB_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{counter}", now_millis())
}

pub fn snapshot() -> Result<AppSnapshot, String> {
    let settings = settings()?;
    let mut jobs = JOBS.lock().unwrap().values().cloned().collect::<Vec<_>>();
    jobs.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(AppSnapshot { jobs, settings })
}

pub fn queued_jobs() -> Vec<PersistedJob> {
    let mut jobs = JOBS
        .lock()
        .unwrap()
        .values()
        .filter(|job| job.queue_state == "queued")
        .cloned()
        .collect::<Vec<_>>();
    jobs.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    jobs
}

pub fn running_jobs_count() -> usize {
    JOBS.lock()
        .unwrap()
        .values()
        .filter(|job| job.queue_state == "running")
        .count()
}

pub fn get_job(job_id: &str) -> Option<PersistedJob> {
    JOBS.lock().unwrap().get(job_id).cloned()
}

pub fn save_job(job: PersistedJob) -> Result<PersistedJob, String> {
    let mut job = job;
    job.updated_at = now_millis();

    let snapshot = {
        let mut jobs = JOBS.lock().unwrap();
        jobs.insert(job.id.clone(), job.clone());
        jobs.clone()
    };

    write_jobs_to_disk(&snapshot)?;
    Ok(job)
}

pub fn update_job<F>(job_id: &str, updater: F) -> Result<PersistedJob, String>
where
    F: FnOnce(&mut PersistedJob),
{
    let (job, snapshot) = {
        let mut jobs = JOBS.lock().unwrap();
        let job = jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job {job_id} nao encontrado"))?;
        updater(job);
        job.updated_at = now_millis();
        (job.clone(), jobs.clone())
    };

    write_jobs_to_disk(&snapshot)?;
    Ok(job)
}

pub fn update_job_in_memory<F>(job_id: &str, updater: F) -> Result<PersistedJob, String>
where
    F: FnOnce(&mut PersistedJob),
{
    let job = {
        let mut jobs = JOBS.lock().unwrap();
        let job = jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("Job {job_id} nao encontrado"))?;
        updater(job);
        job.updated_at = now_millis();
        job.clone()
    };

    Ok(job)
}

pub fn persist_jobs() -> Result<(), String> {
    let snapshot = JOBS.lock().unwrap().clone();
    write_jobs_to_disk(&snapshot)
}

pub fn remove_job(job_id: &str) -> Result<(), String> {
    let snapshot = {
        let mut jobs = JOBS.lock().unwrap();
        jobs.remove(job_id);
        jobs.clone()
    };
    write_jobs_to_disk(&snapshot)
}

pub fn clear_completed_jobs() -> Result<usize, String> {
    let (removed, snapshot) = {
        let mut jobs = JOBS.lock().unwrap();
        let before = jobs.len();
        jobs.retain(|_, job| job.queue_state != "completed");
        (before.saturating_sub(jobs.len()), jobs.clone())
    };
    write_jobs_to_disk(&snapshot)?;
    Ok(removed)
}

pub fn detect_conflicts(
    source: &str,
    destination: &str,
    exclude_job_id: Option<&str>,
) -> (bool, bool) {
    let jobs = JOBS.lock().unwrap();
    let duplicate_source = jobs.values().any(|job| {
        exclude_job_id.map(|id| id != job.id).unwrap_or(true)
            && job.source == source
            && !terminal_queue_state(&job.queue_state)
    });
    let duplicate_destination = jobs.values().any(|job| {
        exclude_job_id.map(|id| id != job.id).unwrap_or(true)
            && job.destination == destination
            && !terminal_queue_state(&job.queue_state)
    });
    (duplicate_source, duplicate_destination)
}

pub fn emit_job_update(app: &AppHandle, job: &PersistedJob) {
    let _ = app.emit("job-updated", job.clone());
}

pub fn emit_job_removed(app: &AppHandle, job_id: &str) {
    let _ = app.emit("job-removed", job_id.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_running_job_to_paused_on_load() {
        let mut job = PersistedJob {
            id: "http-1".into(),
            job_type: "http".into(),
            source: "https://example.com/file.iso".into(),
            name: "file.iso".into(),
            destination: "C:/tmp/file.iso".into(),
            total_bytes: 100,
            downloaded_bytes: 20,
            upload_speed: 0.0,
            download_speed: 12.0,
            peers: 0,
            progress_pct: 20.0,
            state: "downloading".into(),
            queue_state: "running".into(),
            supports_ranges: true,
            connections: 8,
            created_at: 1,
            updated_at: 1,
            error: None,
            torrent_id: None,
            status_detail: None,
            download_speed_5s: 1.0,
            download_speed_30s: 1.0,
            upload_speed_5s: 0.0,
            upload_speed_30s: 0.0,
            peak_download_speed: 0.0,
            peak_upload_speed: 0.0,
            eta_seconds: None,
            queued_peers: 0,
            connecting_peers: 0,
            seen_peers: 0,
            dead_peers: 0,
            not_needed_peers: 0,
            steals: 0,
            metadata_resolved: false,
            metadata_acquired_at: None,
            first_payload_at: None,
            time_to_metadata_ms: None,
            time_to_first_payload_ms: None,
            average_piece_download_ms: None,
            bootstrap_phase: None,
            active_peer_ratio_pct: None,
            diagnostic_code: None,
        };

        normalize_loaded_job(&mut job);

        assert_eq!(job.state, "paused");
        assert_eq!(job.queue_state, "paused");
        assert_eq!(job.download_speed, 0.0);
    }

    #[test]
    fn normalize_http_filename_sanitizes_invalid_characters() {
        assert_eq!(
            normalize_http_filename("movie:2026?.mkv"),
            "movie_2026_.mkv"
        );
        assert_eq!(normalize_http_filename("   "), "download.bin");
    }

    #[test]
    fn normalize_completed_paused_job_to_completed_on_load() {
        let mut job = PersistedJob {
            id: "http-2".into(),
            job_type: "http".into(),
            source: "https://example.com/file.iso".into(),
            name: "file.iso".into(),
            destination: "C:/tmp/file.iso".into(),
            total_bytes: 100,
            downloaded_bytes: 100,
            upload_speed: 0.0,
            download_speed: 0.0,
            peers: 0,
            progress_pct: 100.0,
            state: "paused".into(),
            queue_state: "paused".into(),
            supports_ranges: true,
            connections: 8,
            created_at: 1,
            updated_at: 1,
            error: None,
            torrent_id: None,
            status_detail: None,
            download_speed_5s: 0.0,
            download_speed_30s: 0.0,
            upload_speed_5s: 0.0,
            upload_speed_30s: 0.0,
            peak_download_speed: 0.0,
            peak_upload_speed: 0.0,
            eta_seconds: Some(1),
            queued_peers: 0,
            connecting_peers: 0,
            seen_peers: 0,
            dead_peers: 0,
            not_needed_peers: 0,
            steals: 0,
            metadata_resolved: false,
            metadata_acquired_at: None,
            first_payload_at: None,
            time_to_metadata_ms: None,
            time_to_first_payload_ms: None,
            average_piece_download_ms: None,
            bootstrap_phase: None,
            active_peer_ratio_pct: None,
            diagnostic_code: None,
        };

        normalize_loaded_job(&mut job);

        assert_eq!(job.state, "finished");
        assert_eq!(job.queue_state, "completed");
        assert_eq!(job.progress_pct, 100.0);
        assert_eq!(job.eta_seconds, None);
    }
}
