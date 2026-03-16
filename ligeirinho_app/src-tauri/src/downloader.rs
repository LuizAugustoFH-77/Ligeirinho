use crate::app_state::{self, PersistedJob};
use crate::job_service;
use anyhow::{Context, Result};
use futures::future::join_all;
use lazy_static::lazy_static;
use log::info;
use memmap2::MmapMut;
use reqwest::header::{ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::cell::UnsafeCell;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;
use url::Url;


struct UnsafeMmap {
    mmap: UnsafeCell<MmapMut>,
}

unsafe impl Send for UnsafeMmap {}
unsafe impl Sync for UnsafeMmap {}

impl UnsafeMmap {
    fn new(mmap: MmapMut) -> Self {
        Self {
            mmap: UnsafeCell::new(mmap),
        }
    }

    unsafe fn get_mut(&self) -> &mut MmapMut {
        &mut *self.mmap.get()
    }
}

const STATE_DOWNLOADING: u8 = 0;
const STATE_PAUSED: u8 = 1;
const STATE_CANCELED: u8 = 2;

lazy_static! {
    static ref ACTIVE_DOWNLOADS: Mutex<HashMap<String, Arc<AtomicU8>>> = Mutex::new(HashMap::new());
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct DownloadStateFile {
    job_id: String,
    url: String,
    output_path: String,
    total_size: u64,
    connections: u64,
    supports_ranges: bool,
    chunks: Vec<ChunkState>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ChunkState {
    id: u64,
    start: u64,
    end: u64,
    current_offset: u64,
}

#[derive(Default)]
struct ProgressRuntime {
    last_emit: Option<Instant>,
    last_downloaded: u64,
}

#[derive(Default)]
struct HttpProbe {
    total_size: Option<u64>,
    supports_ranges: bool,
    filename: Option<String>,
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn save_state(state: &DownloadStateFile) -> Result<()> {
    let state_path = app_state::download_state_file(&state.job_id)
        .map_err(anyhow::Error::msg)?;
    if let Some(parent) = state_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string(state)?;
    fs::write(state_path, json)?;
    Ok(())
}

fn load_state(job_id: &str) -> Option<DownloadStateFile> {
    let state_path = app_state::download_state_file(job_id).ok()?;
    let json = fs::read_to_string(state_path).ok()?;
    serde_json::from_str(&json).ok()
}

fn remove_state(job_id: &str) {
    if let Ok(path) = app_state::download_state_file(job_id) {
        let _ = fs::remove_file(path);
    }
}

fn parse_content_disposition_filename(value: &str) -> Option<String> {
    value
        .split(';')
        .find_map(|part| {
            let trimmed = part.trim();
            trimmed
                .strip_prefix("filename=")
                .map(|name| name.trim_matches('"').to_string())
        })
        .filter(|name| !name.is_empty())
}

fn filename_from_url(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .path_segments()
                .and_then(|segments| segments.last().map(|s| s.to_string()))
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "download.bin".to_string())
}

fn parse_content_range_total(value: &str) -> Option<u64> {
    value.rsplit('/').next()?.parse::<u64>().ok()
}

fn apply_probe_from_response(probe: &mut HttpProbe, response: &reqwest::Response, url: &str) {
    probe.supports_ranges |= response.status() == StatusCode::PARTIAL_CONTENT;
    probe.supports_ranges |= response
        .headers()
        .get(ACCEPT_RANGES)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.eq_ignore_ascii_case("bytes"))
        .unwrap_or(false);

    if probe.total_size.is_none() {
        probe.total_size = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_total)
            .or_else(|| {
                response
                    .headers()
                    .get(CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
            });
    }

    if probe.filename.is_none() {
        probe.filename = response
            .headers()
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_disposition_filename)
            .or_else(|| Some(filename_from_url(url)));
    }
}

async fn probe_http(url: &str) -> Result<HttpProbe, String> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .tcp_nodelay(true)
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Falha criando client HTTP: {}", e))?;

    let mut probe = HttpProbe::default();

    if let Ok(response) = client.head(url).send().await {
        if response.status().is_success() {
            apply_probe_from_response(&mut probe, &response, url);
        }
    }

    if probe.total_size.is_none() || probe.filename.is_none() {
        let response = client
            .get(url)
            .header(RANGE, "bytes=0-0")
            .send()
            .await
            .map_err(|e| format!("Falha no fallback GET: {}", e))?;

        if !response.status().is_success() && response.status() != StatusCode::PARTIAL_CONTENT {
            return Err(format!("Servidor retornou erro HTTP {}", response.status()));
        }

        apply_probe_from_response(&mut probe, &response, url);
    }

    if probe.filename.is_none() {
        probe.filename = Some(filename_from_url(url));
    }

    Ok(probe)
}

fn active_token(job_id: &str) -> Result<Arc<AtomicU8>, String> {
    ACTIVE_DOWNLOADS
        .lock()
        .unwrap()
        .get(job_id)
        .cloned()
        .ok_or_else(|| format!("Download ativo {job_id} nao encontrado"))
}

fn install_token(job_id: &str) -> Arc<AtomicU8> {
    let token = Arc::new(AtomicU8::new(STATE_DOWNLOADING));
    ACTIVE_DOWNLOADS
        .lock()
        .unwrap()
        .insert(job_id.to_string(), token.clone());
    token
}

fn clear_token(job_id: &str) {
    ACTIVE_DOWNLOADS.lock().unwrap().remove(job_id);
}

fn remove_job_from_app(app_handle: &AppHandle, job_id: &str) {
    if app_state::remove_job(job_id).is_ok() {
        app_state::emit_job_removed(app_handle, job_id);
    }
}

fn delete_download_destination(job: &PersistedJob, include_files: bool) {
    if !include_files {
        return;
    }

    let destination = PathBuf::from(&job.destination);
    if destination.exists() {
        let _ = fs::remove_file(destination);
    }
}

fn compute_speed(runtime: &mut ProgressRuntime, downloaded: u64, force: bool) -> Option<f64> {
    let now = Instant::now();
    let should_emit = runtime
        .last_emit
        .map(|last| force || now.duration_since(last) >= Duration::from_millis(250))
        .unwrap_or(true);

    if !should_emit {
        return None;
    }

    let speed = runtime
        .last_emit
        .map(|last| {
            let elapsed = now.duration_since(last).as_secs_f64();
            if elapsed > 0.0 {
                downloaded.saturating_sub(runtime.last_downloaded) as f64 / elapsed
            } else {
                0.0
            }
        })
        .unwrap_or(0.0);

    runtime.last_emit = Some(now);
    runtime.last_downloaded = downloaded;
    Some(speed)
}


fn emit_job_progress(
    app_handle: &AppHandle,
    job_id: &str,
    downloaded: u64,
    total: u64,
    speed: f64,
    state: &str,
    status_detail: Option<String>,
) -> Result<PersistedJob, String> {
    let pct = if total > 0 {
        (downloaded as f64 / total as f64) * 100.0
    } else {
        0.0
    };

    let job = app_state::update_job(job_id, |job| {
        job.downloaded_bytes = downloaded;
        job.total_bytes = total;
        job.progress_pct = pct.min(100.0);
        job.download_speed = speed.max(0.0);
        job.download_speed_5s = speed.max(0.0);
        job.download_speed_30s = speed.max(0.0);
        job.peak_download_speed = job.peak_download_speed.max(speed.max(0.0));
        job.upload_speed = 0.0;
        job.state = state.to_string();
        job.queue_state = "running".to_string();
        job.error = None;
        if total > downloaded && speed > 0.0 {
            job.eta_seconds = Some(((total - downloaded) as f64 / speed).ceil() as u64);
        } else {
            job.eta_seconds = None;
        }
        if status_detail.is_some() {
            job.status_detail = status_detail.clone();
        }
    })?;
    app_state::emit_job_update(app_handle, &job);
    Ok(job)
}

async fn update_job_for_probe(
    app_handle: &AppHandle,
    job_id: &str,
    probe: &HttpProbe,
    name: &str,
) -> Result<PersistedJob, String> {
    let job = app_state::update_job(job_id, |job| {
        job.name = name.to_string();
        job.total_bytes = probe.total_size.unwrap_or(job.total_bytes);
        job.supports_ranges = probe.supports_ranges;
        job.progress_pct = if job.total_bytes > 0 {
            (job.downloaded_bytes as f64 / job.total_bytes as f64) * 100.0
        } else {
            0.0
        };
    })?;
    app_state::emit_job_update(app_handle, &job);
    Ok(job)
}

async fn download_sequential(
    client: Client,
    url: Url,
    output_path: PathBuf,
    total_size: Option<u64>,
    job_id: String,
    app_handle: AppHandle,
    token: Arc<AtomicU8>,
) -> Result<()> {
    if output_path.exists() {
        let _ = fs::remove_file(&output_path);
    }

    let mut response = client
        .get(url.clone())
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("Falha no GET sequencial: {}", e))?;

    if !response.status().is_success() {
        anyhow::bail!("Servidor retornou status {}", response.status());
    }

    let discovered_total = total_size.or_else(|| {
        response
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
    });

    let mut file = File::create(&output_path)
        .await
        .with_context(|| format!("Falha criando {}", output_path.display()))?;

    let mut downloaded = 0u64;
    let mut runtime = ProgressRuntime::default();

    while let Some(bytes) = response.chunk().await? {
        match token.load(Ordering::SeqCst) {
            STATE_PAUSED => {
                emit_job_progress(
                    &app_handle,
                    &job_id,
                    downloaded,
                    discovered_total.unwrap_or(downloaded),
                    0.0,
                    "paused",
                    Some("Servidor nao suporta resume; retomar reinicia do zero".to_string()),
                )
                .map_err(anyhow::Error::msg)?;
                file.flush().await.ok();
                return Ok(());
            }
            STATE_CANCELED => {
                file.flush().await.ok();
                let _ = fs::remove_file(&output_path);
                remove_state(&job_id);
                remove_job_from_app(&app_handle, &job_id);
                return Ok(());
            }
            _ => {}
        }

        file.write_all(&bytes).await?;
        downloaded += bytes.len() as u64;

        if let Some(speed) = compute_speed(&mut runtime, downloaded, false) {
            let _ = emit_job_progress(
                &app_handle,
                &job_id,
                downloaded,
                discovered_total.unwrap_or(downloaded),
                speed,
                "downloading",
                None,
            );
        }
    }

    file.flush().await?;
    let final_total = discovered_total.unwrap_or(downloaded);
    let job = app_state::update_job(&job_id, |job| {
        job.downloaded_bytes = final_total;
        job.total_bytes = final_total;
        job.progress_pct = 100.0;
        job.download_speed = 0.0;
        job.state = "finished".to_string();
        job.queue_state = "completed".to_string();
        job.status_detail = Some("Download concluido".to_string());
    })
    .map_err(anyhow::Error::msg)?;
    app_state::emit_job_update(&app_handle, &job);
    Ok(())
}

fn total_downloaded(chunks: &[ChunkState]) -> u64 {
    chunks
        .iter()
        .map(|chunk| chunk.current_offset.saturating_sub(chunk.start))
        .sum()
}

struct AtomicChunkState {
    id: u64,
    start: u64,
    end: u64,
    current_offset: AtomicU64,
}

async fn download_parallel(
    client: Client,
    url: Url,
    total_size: u64,
    chunks: Vec<ChunkState>,
    output_path: PathBuf,
    app_handle: AppHandle,
    token: Arc<AtomicU8>,
    job_id: String,
) -> Result<()> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(&output_path)
        .with_context(|| format!("Erro abrindo {}", output_path.display()))?;

    file.set_len(total_size)
        .context("Falha alocando arquivo no disco")?;

    let mmap = unsafe { MmapMut::map_mut(&file).context("Falha criando memory map")? };
    let unsafe_mmap = Arc::new(UnsafeMmap::new(mmap));

    let mut atomic_chunks = Vec::new();
    for chunk in &chunks {
        atomic_chunks.push(AtomicChunkState {
            id: chunk.id,
            start: chunk.start,
            end: chunk.end,
            current_offset: AtomicU64::new(chunk.current_offset),
        });
    }
    let atomic_chunks = Arc::new(atomic_chunks);

    let mut handles = Vec::new();

    for chunk_idx in 0..chunks.len() {
        let chunk_info = &chunks[chunk_idx];
        if chunk_info.current_offset > chunk_info.end {
            continue;
        }

        let client_c = client.clone();
        let url_c = url.clone();
        let mmap_c = unsafe_mmap.clone();
        let atomic_chunks_c = atomic_chunks.clone();
        let token_c = token.clone();

        let handle = tokio::spawn(async move {
            let chunk_state = &atomic_chunks_c[chunk_idx];
            let mut current_offset = chunk_state.current_offset.load(Ordering::Acquire);
            
            let range_header = format!("bytes={}-{}", current_offset, chunk_state.end);
            let mut response = client_c
                .get(url_c.clone())
                .header(RANGE, range_header)
                .send()
                .await
                .map_err(|e| anyhow::anyhow!("Erro no chunk {}: {}", chunk_state.id, e))?;

            if !response.status().is_success() && response.status() != StatusCode::PARTIAL_CONTENT {
                anyhow::bail!("Chunk {} retornou status {}", chunk_state.id, response.status());
            }

            while let Some(bytes) = response.chunk().await? {
                match token_c.load(Ordering::Relaxed) {
                    STATE_PAUSED | STATE_CANCELED => break,
                    _ => {}
                }

                let len = bytes.len() as u64;
                unsafe {
                    let mmap_mut = mmap_c.get_mut();
                    let start_idx = current_offset as usize;
                    let dst = &mut mmap_mut[start_idx..start_idx + len as usize];
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.as_mut_ptr(), bytes.len());
                }
                current_offset += len;
                chunk_state.current_offset.store(current_offset, Ordering::Release);
            }

            Ok::<(), anyhow::Error>(())
        });

        handles.push(handle);
    }

    let ticker_chunks = atomic_chunks.clone();
    let ticker_app_handle = app_handle.clone();
    let ticker_job_id = job_id.clone();
    let ticker_url = url.clone();
    let ticker_output_path = output_path.clone();
    let ticker_token = token.clone();
    
    let ticker_handle = tokio::spawn(async move {
        let mut runtime = ProgressRuntime::default();
        let mut last_save = Instant::now();
        
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            
            let state = ticker_token.load(Ordering::Relaxed);
            if state == STATE_PAUSED || state == STATE_CANCELED {
                break;
            }
            
            let mut downloaded = 0;
            let mut current_chunks_state = Vec::with_capacity(ticker_chunks.len());
            
            for ac in ticker_chunks.iter() {
                let cur = ac.current_offset.load(Ordering::Acquire);
                downloaded += cur.saturating_sub(ac.start);
                current_chunks_state.push(ChunkState {
                    id: ac.id,
                    start: ac.start,
                    end: ac.end,
                    current_offset: cur,
                });
            }
            
            if let Some(speed) = compute_speed(&mut runtime, downloaded, false) {
                let _ = emit_job_progress(
                    &ticker_app_handle,
                    &ticker_job_id,
                    downloaded,
                    total_size,
                    speed,
                    "downloading",
                    None,
                );
            }
            
            if last_save.elapsed() >= Duration::from_secs(1) {
                last_save = Instant::now();
                let _ = save_state(&DownloadStateFile {
                    job_id: ticker_job_id.clone(),
                    url: ticker_url.to_string(),
                    output_path: ticker_output_path.to_string_lossy().to_string(),
                    total_size,
                    connections: current_chunks_state.len() as u64,
                    supports_ranges: true,
                    chunks: current_chunks_state,
                });
            }
            
            if downloaded >= total_size {
                break;
            }
        }
    });

    let results = join_all(handles).await;
    ticker_handle.abort();

    let mut worker_error = None;
    for result in results {
        match result {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                worker_error = Some(err.to_string());
                break;
            }
            Err(err) => {
                worker_error = Some(format!("Worker panic: {}", err));
                break;
            }
        }
    }

    if let Some(err) = worker_error {
        let job = app_state::update_job(&job_id, |job| {
            job.state = "error".to_string();
            job.queue_state = "failed".to_string();
            job.download_speed = 0.0;
            job.error = Some(err.clone());
            job.status_detail = Some("Falha em um dos chunks do download".to_string());
        })
        .map_err(anyhow::Error::msg)?;
        app_state::emit_job_update(&app_handle, &job);
        remove_state(&job_id);
        return Ok(());
    }

    let final_status = token.load(Ordering::SeqCst);
    
    let mut final_chunks = Vec::with_capacity(atomic_chunks.len());
    let mut downloaded = 0;
    for ac in atomic_chunks.iter() {
        let cur = ac.current_offset.load(Ordering::Acquire);
        downloaded += cur.saturating_sub(ac.start);
        final_chunks.push(ChunkState {
            id: ac.id,
            start: ac.start,
            end: ac.end,
            current_offset: cur,
        });
    }

    if final_status == STATE_PAUSED {
        save_state(&DownloadStateFile {
            job_id: job_id.clone(),
            url: url.to_string(),
            output_path: output_path.to_string_lossy().to_string(),
            total_size,
            connections: final_chunks.len() as u64,
            supports_ranges: true,
            chunks: final_chunks,
        })?;

        let job = app_state::update_job(&job_id, |job| {
            job.downloaded_bytes = downloaded;
            job.total_bytes = total_size;
            job.progress_pct = (downloaded as f64 / total_size as f64) * 100.0;
            job.download_speed = 0.0;
            job.state = "paused".to_string();
            job.queue_state = "paused".to_string();
            job.status_detail = Some("Download pausado".to_string());
        })
        .map_err(anyhow::Error::msg)?;
        app_state::emit_job_update(&app_handle, &job);
        return Ok(());
    }

    if final_status == STATE_CANCELED {
        remove_state(&job_id);
        let _ = fs::remove_file(&output_path);
        remove_job_from_app(&app_handle, &job_id);
        return Ok(());
    }

    let final_mmap = match Arc::try_unwrap(unsafe_mmap) {
        Ok(u) => u.mmap.into_inner(),
        Err(_) => anyhow::bail!("memory map ainda referenciado"),
    };
    final_mmap.flush().context("Falha no flush final do arquivo")?;
    remove_state(&job_id);

    let job = app_state::update_job(&job_id, |job| {
        job.downloaded_bytes = total_size;
        job.total_bytes = total_size;
        job.progress_pct = 100.0;
        job.download_speed = 0.0;
        job.state = "finished".to_string();
        job.queue_state = "completed".to_string();
        job.status_detail = Some("Download concluido".to_string());
    })
    .map_err(anyhow::Error::msg)?;
    app_state::emit_job_update(&app_handle, &job);

    Ok(())
}

async fn run_download(job: PersistedJob, app_handle: AppHandle, token: Arc<AtomicU8>) -> Result<()> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .tcp_nodelay(true)
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .build()
        .context("Falha criando client HTTP")?;

    let parsed_url = Url::parse(&job.source).context("URL invalida")?;
    let output_path = PathBuf::from(&job.destination);

    if let Some(state) = load_state(&job.id) {
        let _ = emit_job_progress(
            &app_handle,
            &job.id,
            total_downloaded(&state.chunks),
            state.total_size,
            0.0,
            "downloading",
            Some("Retomando download salvo".to_string()),
        );

        return download_parallel(
            client,
            parsed_url,
            state.total_size,
            state.chunks,
            output_path,
            app_handle,
            token,
            job.id,
        )
        .await;
    }

    let probe = probe_http(&job.source)
        .await
        .map_err(anyhow::Error::msg)?;
    let _ = update_job_for_probe(&app_handle, &job.id, &probe, &job.name).await;

    if probe.supports_ranges && probe.total_size.unwrap_or(0) > 0 && job.connections > 1 {
        let total_size = probe.total_size.unwrap_or(0);
        let chunk_size = (total_size / job.connections).max(1);
        let mut chunks = Vec::new();

        for i in 0..job.connections {
            let start = i * chunk_size;
            let end = if i == job.connections - 1 {
                total_size - 1
            } else {
                start + chunk_size - 1
            };

            chunks.push(ChunkState {
                id: i,
                start,
                end,
                current_offset: start,
            });
        }

        save_state(&DownloadStateFile {
            job_id: job.id.clone(),
            url: job.source.clone(),
            output_path: job.destination.clone(),
            total_size,
            connections: job.connections,
            supports_ranges: true,
            chunks: chunks.clone(),
        })?;

        download_parallel(
            client,
            parsed_url,
            total_size,
            chunks,
            output_path,
            app_handle,
            token,
            job.id,
        )
        .await
    } else {
        download_sequential(
            client,
            parsed_url,
            output_path,
            probe.total_size,
            job.id,
            app_handle,
            token,
        )
        .await
    }
}

pub(crate) fn spawn_download(job: PersistedJob, app_handle: AppHandle) {
    let job_id = job.id.clone();
    let token = install_token(&job_id);

    tokio::spawn(async move {
        let result = run_download(job.clone(), app_handle.clone(), token.clone()).await;
        clear_token(&job_id);

        if let Err(err) = result {
            let job = app_state::update_job(&job_id, |job| {
                job.state = "error".to_string();
                job.queue_state = "failed".to_string();
                job.download_speed = 0.0;
                job.error = Some(err.to_string());
                job.status_detail = Some("Falha no pipeline HTTP".to_string());
            });

            if let Ok(job) = job {
                app_state::emit_job_update(&app_handle, &job);
            }
        }

        let _ = job_service::on_job_ended(&app_handle, &job_id).await;
    });
}

#[tauri::command]
pub async fn start_download(
    url: String,
    connections: Option<u64>,
    output_dir: Option<String>,
    filename_override: Option<String>,
    enqueue: Option<bool>,
    app_handle: AppHandle,
) -> Result<PersistedJob, String> {
    let resolved_output_dir = app_state::resolve_download_dir(output_dir)?;
    let probe = probe_http(&url).await?;
    let requested_name = filename_override
        .or_else(|| probe.filename.clone())
        .unwrap_or_else(|| filename_from_url(&url));
    let name = app_state::normalize_http_filename(&requested_name);
    let destination = job_service::validate_destination_available(&url, &resolved_output_dir, &name, None)?;

    if let Some(parent) = Path::new(&destination).parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha criando pasta de destino: {}", e))?;
    }

    let now = now_millis();
    let queue_requested = job_service::should_enqueue(enqueue)?;
    let job = PersistedJob {
        id: app_state::next_job_id("http"),
        job_type: "http".to_string(),
        source: url,
        name,
        destination,
        total_bytes: probe.total_size.unwrap_or(0),
        downloaded_bytes: 0,
        upload_speed: 0.0,
        download_speed: 0.0,
        peers: 0,
        progress_pct: 0.0,
        state: if queue_requested {
            "queued".to_string()
        } else {
            "downloading".to_string()
        },
        queue_state: if queue_requested {
            "queued".to_string()
        } else {
            "running".to_string()
        },
        supports_ranges: probe.supports_ranges,
        connections: connections.unwrap_or(app_state::default_connections()?),
        created_at: now,
        updated_at: now,
        error: None,
        torrent_id: None,
        status_detail: Some(if queue_requested {
            "Aguardando vaga na fila".to_string()
        } else {
            "Preparando download HTTP".to_string()
        }),
        download_speed_5s: 0.0,
        download_speed_30s: 0.0,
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

    let saved = app_state::save_job(job)?;
    info!(
        "http job created: id={} queued={} ranges={} connections={} destination={}",
        saved.id,
        queue_requested,
        saved.supports_ranges,
        saved.connections,
        saved.destination
    );
    app_state::emit_job_update(&app_handle, &saved);
    if queue_requested {
        let _ = job_service::pump_queue(&app_handle).await?;
    } else {
        spawn_download(saved.clone(), app_handle.clone());
    }
    Ok(saved)
}

#[tauri::command]
pub async fn pause_download(job_id: String, app_handle: AppHandle) -> Result<(), String> {
    if let Some(job) = app_state::get_job(&job_id) {
        if job.queue_state == "queued" {
            return Err("Downloads enfileirados ainda nao iniciaram; use cancelar".to_string());
        }
    }
    let token = active_token(&job_id)?;
    token.store(STATE_PAUSED, Ordering::SeqCst);
    info!("pause requested for http job {}", job_id);
    let job = app_state::update_job(&job_id, |job| {
        job.state = "paused".to_string();
        job.queue_state = "paused".to_string();
        job.download_speed = 0.0;
        job.status_detail = Some("Pausa solicitada".to_string());
    })?;
    app_state::emit_job_update(&app_handle, &job);
    let _ = job_service::pump_queue(&app_handle).await?;
    Ok(())
}

#[tauri::command]
pub async fn cancel_download(
    job_id: String,
    delete_files: Option<bool>,
    app_handle: AppHandle,
) -> Result<(), String> {
    info!("cancel requested for http job {}", job_id);
    let existing_job = app_state::get_job(&job_id);
    if let Ok(token) = active_token(&job_id) {
        token.store(STATE_CANCELED, Ordering::SeqCst);
    }
    // Remove immediately so the UI reflects the cancel right away.
    // The download task will also try to clean up but that's harmless.
    remove_state(&job_id);
    if let Some(job) = existing_job {
        delete_download_destination(&job, delete_files.unwrap_or(false));
    }
    remove_job_from_app(&app_handle, &job_id);
    let _ = job_service::pump_queue(&app_handle).await?;
    Ok(())
}

#[tauri::command]
pub async fn resume_download(job_id: String, app_handle: AppHandle) -> Result<PersistedJob, String> {
    let existing = app_state::get_job(&job_id)
        .ok_or_else(|| format!("Job HTTP {job_id} nao encontrado"))?;

    if existing.job_type != "http" {
        return Err("O job informado nao e HTTP".to_string());
    }

    if ACTIVE_DOWNLOADS.lock().unwrap().contains_key(&job_id) {
        return Err("Esse download ja esta em execucao".to_string());
    }

    if app_state::running_jobs_count() as u64 >= app_state::max_concurrent_jobs()? {
        let queued = app_state::update_job(&job_id, |job| {
            job.state = "queued".to_string();
            job.queue_state = "queued".to_string();
            job.download_speed = 0.0;
            job.download_speed_5s = 0.0;
            job.download_speed_30s = 0.0;
            job.eta_seconds = None;
            job.error = None;
            job.status_detail = Some(if job.supports_ranges {
                "Aguardando vaga para retomar download".to_string()
            } else {
                "Aguardando vaga; sem resume, o download reiniciara do zero".to_string()
            });
        })?;

        app_state::emit_job_update(&app_handle, &queued);
        return Ok(queued);
    }

    info!("resume requested for http job {}", job_id);

    let job = app_state::update_job(&job_id, |job| {
        job.state = "downloading".to_string();
        job.queue_state = "running".to_string();
        job.download_speed = 0.0;
        job.error = None;
        if !job.supports_ranges {
            job.downloaded_bytes = 0;
            job.progress_pct = 0.0;
            job.status_detail = Some("Retomando do zero: servidor sem suporte a resume".to_string());
        } else {
            job.status_detail = Some("Retomando download".to_string());
        }
    })?;

    app_state::emit_job_update(&app_handle, &job);
    spawn_download(job.clone(), app_handle);
    Ok(job)
}
