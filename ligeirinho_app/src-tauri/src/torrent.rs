use crate::app_state::{self, PersistedJob};
use crate::job_service;
use librqbit::api::TorrentIdOrHash;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ConnectionOptions, ListenerMode, ListenerOptions,
    PeerConnectionOptions, Session, SessionOptions, SessionPersistenceConfig, TorrentStatsState,
};
use log::{info, warn};
use std::fs;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;
use tokio::sync::Mutex;
use tokio::time::{sleep, Duration};
use tokio_util::sync::CancellationToken;
use url::Url;

lazy_static::lazy_static! {
    static ref TORRENT_SESSION: Mutex<Option<Arc<Session>>> = Mutex::new(None);
    static ref TORRENT_WATCHERS: Mutex<HashMap<String, CancellationToken>> = Mutex::new(HashMap::new());
}

const TORRENT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TORRENT_RW_TIMEOUT: Duration = Duration::from_secs(60);
const TORRENT_KEEPALIVE: Duration = Duration::from_secs(20);
const TORRENT_INIT_LIMIT: usize = 64;
const TORRENT_PEER_LIMIT: usize = 200;
const TORRENT_FORCE_TRACKER_INTERVAL: Duration = Duration::from_secs(600);
const TORRENT_LOG_INTERVAL_MS: u64 = 5_000;
const WATCHER_POLL_MS: u64 = 1_500;
const WATCHER_PERSIST_INTERVAL_MS: u64 = 10_000;
const EXTRA_PUBLIC_TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://explodie.org:6969/announce",
    "udp://tracker.openbittorrent.com:6969/announce",
    "udp://tracker.internetwarriors.net:1337/announce",
    "udp://tracker.moeking.me:6969/announce",
    "udp://tracker.dler.org:6969/announce",
    "udp://exodus.desync.com:6969/announce",
    "https://opentracker.i2p.rocks:443/announce",
    "https://tracker.tamersunion.org:443/announce",
    "https://tracker.foreverpirates.co:443/announce",
];

#[derive(Clone)]
struct SpeedSample {
    at: u64,
    download_speed: f64,
    upload_speed: f64,
}

struct WatcherRuntime {
    started_at: u64,
    metadata_acquired_at: Option<u64>,
    first_payload_at: Option<u64>,
    peak_download_speed: f64,
    peak_upload_speed: f64,
    samples: Vec<SpeedSample>,
    last_logged_at: Option<u64>,
    last_logged_state: Option<String>,
    last_persist_at: Option<u64>,
}

fn bootstrap_phase(
    metadata_resolved: bool,
    first_payload_at: Option<u64>,
    started_at: u64,
    now: u64,
) -> String {
    if !metadata_resolved {
        return "metadata".to_string();
    }
    if first_payload_at.is_none() {
        return "first-payload".to_string();
    }
    if now.saturating_sub(started_at) <= 30_000 {
        return "stabilizing".to_string();
    }
    "steady".to_string()
}

impl WatcherRuntime {
    fn new(started_at: u64) -> Self {
        Self {
            started_at,
            metadata_acquired_at: None,
            first_payload_at: None,
            peak_download_speed: 0.0,
            peak_upload_speed: 0.0,
            samples: Vec::new(),
            last_logged_at: None,
            last_logged_state: None,
            last_persist_at: None,
        }
    }

    fn push_sample(&mut self, now: u64, download_speed: f64, upload_speed: f64) {
        self.peak_download_speed = self.peak_download_speed.max(download_speed);
        self.peak_upload_speed = self.peak_upload_speed.max(upload_speed);
        self.samples.push(SpeedSample {
            at: now,
            download_speed,
            upload_speed,
        });
        self.samples
            .retain(|sample| now.saturating_sub(sample.at) <= 30_000);
    }

    fn average_download_speed(&self, window_ms: u64) -> f64 {
        average_speed(&self.samples, window_ms, true)
    }

    fn average_upload_speed(&self, window_ms: u64) -> f64 {
        average_speed(&self.samples, window_ms, false)
    }
}

fn should_persist_runtime(runtime: &mut WatcherRuntime, now: u64, force: bool) -> bool {
    let should_persist = runtime
        .last_persist_at
        .map(|last| force || now.saturating_sub(last) >= WATCHER_PERSIST_INTERVAL_MS)
        .unwrap_or(true);

    if should_persist {
        runtime.last_persist_at = Some(now);
    }

    should_persist
}

fn should_emit_runtime_log(runtime: &mut WatcherRuntime, state: &str, now: u64) -> bool {
    let state_changed = runtime.last_logged_state.as_deref() != Some(state);
    let interval_elapsed = runtime
        .last_logged_at
        .map(|last| now.saturating_sub(last) >= TORRENT_LOG_INTERVAL_MS)
        .unwrap_or(true);

    if state_changed || interval_elapsed {
        runtime.last_logged_at = Some(now);
        runtime.last_logged_state = Some(state.to_string());
        return true;
    }

    false
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn infer_torrent_name(source: &str) -> String {
    if source.starts_with("magnet:") {
        return source
            .split("dn=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .map(|s| urlencoding::decode(s).unwrap_or_default().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Magnet Link".to_string());
    }

    Path::new(source)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Torrent".to_string())
}

fn average_speed(samples: &[SpeedSample], window_ms: u64, is_download: bool) -> f64 {
    let now = now_millis();
    let filtered = samples
        .iter()
        .filter(|sample| now.saturating_sub(sample.at) <= window_ms)
        .collect::<Vec<_>>();

    if filtered.is_empty() {
        return 0.0;
    }

    let sum = filtered
        .iter()
        .map(|sample| if is_download { sample.download_speed } else { sample.upload_speed })
        .sum::<f64>();

    sum / filtered.len() as f64
}

fn default_public_trackers() -> HashSet<Url> {
    EXTRA_PUBLIC_TRACKERS
        .iter()
        .filter_map(|tracker| Url::parse(tracker).ok())
        .collect()
}

fn source_needs_metadata(source: &str) -> bool {
    source.starts_with("magnet:")
}

fn competing_running_jobs(current_job_queue_state: &str, running_jobs_count: usize) -> usize {
    if current_job_queue_state == "running" {
        running_jobs_count.saturating_sub(1)
    } else {
        running_jobs_count
    }
}

fn torrent_runtime_worker_threads() -> usize {
    std::thread::available_parallelism()
        .map(|parallelism| parallelism.get().clamp(8, 24))
        .unwrap_or(8)
}

async fn get_or_init_session(default_output_dir: &str) -> Result<Arc<Session>, String> {
    let mut guard = TORRENT_SESSION.lock().await;
    if let Some(session) = guard.as_ref() {
        return Ok(session.clone());
    }

    let output_path = PathBuf::from(default_output_dir);
    std::fs::create_dir_all(&output_path)
        .map_err(|e| format!("Erro criando pasta de downloads: {}", e))?;

    let persistence_dir = app_state::torrent_session_dir()?;
    std::fs::create_dir_all(&persistence_dir)
        .map_err(|e| format!("Erro criando pasta de persistencia torrent: {}", e))?;

    let session = Session::new_with_opts(
        output_path,
        SessionOptions {
            fastresume: true,
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(persistence_dir),
            }),
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpAndUtp,
                listen_addr: std::net::SocketAddr::new(std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED), 0),
                enable_upnp_port_forwarding: true,
                ..Default::default()
            }),
            connect: Some(ConnectionOptions {
                enable_tcp: true,
                peer_opts: Some(PeerConnectionOptions {
                    connect_timeout: Some(TORRENT_CONNECT_TIMEOUT),
                    read_write_timeout: Some(TORRENT_RW_TIMEOUT),
                    keep_alive_interval: Some(TORRENT_KEEPALIVE),
                }),
                ..Default::default()
            }),
            concurrent_init_limit: Some(TORRENT_INIT_LIMIT),
            runtime_worker_threads: Some(torrent_runtime_worker_threads()),
            trackers: default_public_trackers(),
            peer_limit: Some(TORRENT_PEER_LIMIT),
            ..Default::default()
        },
    )
    .await
    .map_err(|e| format!("Falha ao iniciar sessao torrent: {}", e))?;

    info!("torrent session initialized at {}", default_output_dir);
    info!(
        "torrent session config: peer_limit={} connect_timeout_s={} rw_timeout_s={} keepalive_s={} trackers={} init_limit={} poll_ms={} tracker_interval_s={} worker_threads={}",
        TORRENT_PEER_LIMIT,
        TORRENT_CONNECT_TIMEOUT.as_secs(),
        TORRENT_RW_TIMEOUT.as_secs(),
        TORRENT_KEEPALIVE.as_secs(),
        EXTRA_PUBLIC_TRACKERS.len(),
        TORRENT_INIT_LIMIT,
        WATCHER_POLL_MS,
        TORRENT_FORCE_TRACKER_INTERVAL.as_secs(),
        torrent_runtime_worker_threads(),
    );
    *guard = Some(session.clone());
    Ok(session)
}

async fn stop_watcher(job_id: &str) {
    let mut watchers = TORRENT_WATCHERS.lock().await;
    if let Some(token) = watchers.remove(job_id) {
        token.cancel();
    }
}

fn torrent_status_detail(
    metadata_resolved: bool,
    peers: u32,
    live_peers: u32,
    queued_peers: u32,
    connecting_peers: u32,
    seen_peers: u32,
    avg5: f64,
    avg30: f64,
    state: &str,
    error: &Option<String>,
    startup_grace: bool,
) -> Option<String> {
    if let Some(error) = error {
        return Some(error.clone());
    }

    if !metadata_resolved && state == "connecting" {
        return Some("Obtendo metadata do magnet para iniciar as primeiras pecas".to_string());
    }

    if state == "paused" {
        return Some("Torrent pausado".to_string());
    }

    if state == "connecting" && peers == 0 {
        return Some("Abrindo descoberta inicial de peers na DHT e nos trackers".to_string());
    }

    if state == "connecting" && metadata_resolved && seen_peers > 0 {
        return Some("Peers encontrados; iniciando requisicao das primeiras pecas".to_string());
    }

    if !metadata_resolved && peers > 0 {
        return Some("Peers encontrados, aguardando troca de metadados".to_string());
    }

    if startup_grace && matches!(state, "connecting" | "downloading") {
        return Some("Conexoes iniciais aquecendo para estabilizar o swarm".to_string());
    }

    if state == "downloading" && live_peers <= 1 {
        return Some("Poucos peers ativos transferindo dados".to_string());
    }

    if state == "downloading" && connecting_peers > live_peers.saturating_mul(3) {
        return Some("Muitas conexoes em handshake e poucas transferencias ativas".to_string());
    }

    if state == "downloading" && seen_peers > live_peers.saturating_mul(6) && live_peers <= 2 {
        return Some("Swarm visivel, mas poucos peers realmente uteis".to_string());
    }

    if state == "downloading" && avg5 < 512.0 * 1024.0 && queued_peers > 8 {
        return Some("Fila de peers existe, mas a taxa atual continua baixa".to_string());
    }

    if state == "downloading" && avg30 > 0.0 && avg5 < avg30 * 0.55 {
        return Some("Velocidade caiu nas ultimas amostras".to_string());
    }

    if state == "seeding" {
        return Some("Download concluido; agora semeando".to_string());
    }

    None
}

fn diagnostic_code(
    metadata_resolved: bool,
    live_peers: u32,
    queued_peers: u32,
    connecting_peers: u32,
    seen_peers: u32,
    avg5: f64,
    avg30: f64,
    state: &str,
    error: &Option<String>,
    startup_grace: bool,
) -> Option<String> {
    if error.is_some() {
        return Some("error".to_string());
    }
    if state == "paused" {
        return Some("paused".to_string());
    }
    if !metadata_resolved && live_peers == 0 && seen_peers == 0 {
        return Some("metadata-no-peers".to_string());
    }
    if !metadata_resolved && seen_peers > 0 {
        return Some("metadata-pending".to_string());
    }
    if startup_grace && matches!(state, "connecting" | "downloading") {
        return Some("starting".to_string());
    }
    if state == "downloading" && live_peers <= 1 {
        return Some("few-live-peers".to_string());
    }
    if state == "downloading" && connecting_peers > live_peers.saturating_mul(3) {
        return Some("handshake-bottleneck".to_string());
    }
    if state == "downloading" && seen_peers > live_peers.saturating_mul(6) && live_peers <= 2 {
        return Some("weak-swarm".to_string());
    }
    if state == "downloading" && avg5 < 512.0 * 1024.0 && queued_peers > 8 {
        return Some("low-throughput-with-queue".to_string());
    }
    if state == "downloading" && avg30 > 0.0 && avg5 < avg30 * 0.55 {
        return Some("speed-falling".to_string());
    }
    if state == "seeding" {
        return Some("seeding".to_string());
    }
    Some("healthy".to_string())
}

fn map_torrent_state(stats: &librqbit::TorrentStats) -> String {
    match stats.state {
        TorrentStatsState::Paused => "paused".to_string(),
        TorrentStatsState::Error => "error".to_string(),
        TorrentStatsState::Initializing => "connecting".to_string(),
        TorrentStatsState::Live => {
            if stats.finished {
                if stats
                    .live
                    .as_ref()
                    .map(|live| live.upload_speed.mbps > 0.0)
                    .unwrap_or(false)
                {
                    "seeding".to_string()
                } else {
                    "finished".to_string()
                }
            } else {
                "downloading".to_string()
            }
        }
    }
}

fn spawn_watcher(
    job_id: String,
    torrent_id: usize,
    handle: Arc<librqbit::ManagedTorrent>,
    session: Arc<Session>,
    app_handle: AppHandle,
) {
    tokio::spawn(async move {
        stop_watcher(&job_id).await;

        let cancel_token = CancellationToken::new();
        TORRENT_WATCHERS
            .lock()
            .await
            .insert(job_id.clone(), cancel_token.clone());

        let started_at = app_state::get_job(&job_id)
            .map(|job| job.created_at)
            .unwrap_or_else(now_millis);
        let mut runtime = WatcherRuntime::new(started_at);

        loop {
            if cancel_token.is_cancelled() {
                break;
            }

            sleep(Duration::from_millis(WATCHER_POLL_MS)).await;
            if cancel_token.is_cancelled() {
                break;
            }

            let stats = handle.stats();
            let name = handle
                .name()
                .unwrap_or_else(|| format!("Torrent #{}", torrent_id));

            let (download_speed, upload_speed, peers) = match &stats.live {
                Some(live) => (
                    live.download_speed.mbps * 1024.0 * 1024.0,
                    live.upload_speed.mbps * 1024.0 * 1024.0,
                    live.snapshot.peer_stats.live as u32,
                ),
                None => (0.0, 0.0, 0),
            };
            let now = now_millis();
            runtime.push_sample(now, download_speed, upload_speed);

            let state = map_torrent_state(&stats);
            if stats.finished && !app_state::should_keep_seeding().unwrap_or(true) {
                let _ = session.pause(&handle).await;
            }
            let pct = if stats.total_bytes > 0 {
                (stats.progress_bytes as f64 / stats.total_bytes as f64) * 100.0
            } else {
                0.0
            };
            let metadata_resolved = stats.total_bytes > 0;
            if metadata_resolved && runtime.metadata_acquired_at.is_none() {
                runtime.metadata_acquired_at = Some(now);
            }
            if stats.progress_bytes > 0 && runtime.first_payload_at.is_none() {
                runtime.first_payload_at = Some(now);
            }
            let avg5 = runtime.average_download_speed(5_000);
            let avg30 = runtime.average_download_speed(30_000);
            let up5 = runtime.average_upload_speed(5_000);
            let up30 = runtime.average_upload_speed(30_000);
            let startup_grace = runtime.first_payload_at.is_none()
                && now.saturating_sub(runtime.started_at) <= 15_000;
            let eta_seconds = if stats.total_bytes > stats.progress_bytes && avg5 > 0.0 {
                Some(((stats.total_bytes - stats.progress_bytes) as f64 / avg5).ceil() as u64)
            } else {
                None
            };

            let (queued_peers, connecting_peers, seen_peers, dead_peers, not_needed_peers, steals, avg_piece_ms) =
                match &stats.live {
                    Some(live) => (
                        live.snapshot.peer_stats.queued as u32,
                        live.snapshot.peer_stats.connecting as u32,
                        live.snapshot.peer_stats.seen as u32,
                        live.snapshot.peer_stats.dead as u32,
                        live.snapshot.peer_stats.not_needed as u32,
                        live.snapshot.peer_stats.steals as u32,
                        live.average_piece_download_time.map(|duration| duration.as_millis() as u64),
                    ),
                    None => (0, 0, 0, 0, 0, 0, None),
                };
            let active_peer_ratio_pct = if seen_peers > 0 {
                Some(((peers as f64 / seen_peers as f64) * 100.0).round())
            } else if peers > 0 {
                Some(100.0)
            } else {
                None
            };
            let bootstrap_phase = bootstrap_phase(
                metadata_resolved,
                runtime.first_payload_at,
                runtime.started_at,
                now,
            );

            let detail = torrent_status_detail(
                metadata_resolved,
                peers,
                peers,
                queued_peers,
                connecting_peers,
                seen_peers,
                avg5,
                avg30,
                &state,
                &stats.error,
                startup_grace,
            );
            let diagnostic = diagnostic_code(
                metadata_resolved,
                peers,
                queued_peers,
                connecting_peers,
                seen_peers,
                avg5,
                avg30,
                &state,
                &stats.error,
                startup_grace,
            );

            if should_emit_runtime_log(&mut runtime, &state, now) {
                info!(
                    "torrent-runtime job_id={} torrent_id={} state={} progress_bytes={} total_bytes={} dl_bps={:.0} ul_bps={:.0} dl5_bps={:.0} dl30_bps={:.0} peers_live={} peers_connecting={} peers_queued={} peers_seen={} peers_dead={} peers_not_needed={} metadata={} first_payload={} bootstrap={} diagnostic={}",
                    job_id,
                    torrent_id,
                    state,
                    stats.progress_bytes,
                    stats.total_bytes,
                    download_speed,
                    upload_speed,
                    avg5,
                    avg30,
                    peers,
                    connecting_peers,
                    queued_peers,
                    seen_peers,
                    dead_peers,
                    not_needed_peers,
                    metadata_resolved,
                    runtime.first_payload_at.is_some(),
                    bootstrap_phase,
                    diagnostic.clone().unwrap_or_else(|| "none".to_string()),
                );
            }

            let keep_seeding = app_state::should_keep_seeding().unwrap_or(true);
            let effective_state = if stats.finished && keep_seeding {
                "seeding".to_string()
            } else if stats.finished {
                "finished".to_string()
            } else {
                state.clone()
            };
            let should_persist = should_persist_runtime(
                &mut runtime,
                now,
                matches!(effective_state.as_str(), "finished" | "paused" | "error"),
            );
            let update = if should_persist {
                app_state::update_job(&job_id, |job| {
                    job.torrent_id = Some(torrent_id);
                    job.name = name.clone();
                    job.downloaded_bytes = stats.progress_bytes;
                    job.total_bytes = stats.total_bytes;
                    job.download_speed = avg5;
                    job.download_speed_5s = avg5;
                    job.download_speed_30s = avg30;
                    job.upload_speed = up5;
                    job.upload_speed_5s = up5;
                    job.upload_speed_30s = up30;
                    job.peak_download_speed = runtime.peak_download_speed;
                    job.peak_upload_speed = runtime.peak_upload_speed;
                    job.eta_seconds = eta_seconds;
                    job.peers = peers;
                    job.queued_peers = queued_peers;
                    job.connecting_peers = connecting_peers;
                    job.seen_peers = seen_peers;
                    job.dead_peers = dead_peers;
                    job.not_needed_peers = not_needed_peers;
                    job.steals = steals;
                    job.metadata_resolved = metadata_resolved;
                    job.metadata_acquired_at = runtime.metadata_acquired_at;
                    job.first_payload_at = runtime.first_payload_at;
                    job.time_to_metadata_ms = runtime
                        .metadata_acquired_at
                        .map(|at| at.saturating_sub(runtime.started_at));
                    job.time_to_first_payload_ms = runtime
                        .first_payload_at
                        .map(|at| at.saturating_sub(runtime.started_at));
                    job.average_piece_download_ms = avg_piece_ms;
                    job.bootstrap_phase = Some(bootstrap_phase.clone());
                    job.active_peer_ratio_pct = active_peer_ratio_pct;
                    job.diagnostic_code = diagnostic.clone();
                    job.progress_pct = pct.min(100.0);
                    job.state = effective_state.clone();
                    job.queue_state = if effective_state == "error" {
                        "failed".to_string()
                    } else if effective_state == "paused" {
                        "paused".to_string()
                    } else if effective_state == "finished" {
                        "completed".to_string()
                    } else {
                        "running".to_string()
                    };
                    job.error = stats.error.clone();
                    job.status_detail = detail.clone();
                })
            } else {
                app_state::update_job_in_memory(&job_id, |job| {
                    job.torrent_id = Some(torrent_id);
                    job.name = name.clone();
                    job.downloaded_bytes = stats.progress_bytes;
                    job.total_bytes = stats.total_bytes;
                    job.download_speed = avg5;
                    job.download_speed_5s = avg5;
                    job.download_speed_30s = avg30;
                    job.upload_speed = up5;
                    job.upload_speed_5s = up5;
                    job.upload_speed_30s = up30;
                    job.peak_download_speed = runtime.peak_download_speed;
                    job.peak_upload_speed = runtime.peak_upload_speed;
                    job.eta_seconds = eta_seconds;
                    job.peers = peers;
                    job.queued_peers = queued_peers;
                    job.connecting_peers = connecting_peers;
                    job.seen_peers = seen_peers;
                    job.dead_peers = dead_peers;
                    job.not_needed_peers = not_needed_peers;
                    job.steals = steals;
                    job.metadata_resolved = metadata_resolved;
                    job.metadata_acquired_at = runtime.metadata_acquired_at;
                    job.first_payload_at = runtime.first_payload_at;
                    job.time_to_metadata_ms = runtime
                        .metadata_acquired_at
                        .map(|at| at.saturating_sub(runtime.started_at));
                    job.time_to_first_payload_ms = runtime
                        .first_payload_at
                        .map(|at| at.saturating_sub(runtime.started_at));
                    job.average_piece_download_ms = avg_piece_ms;
                    job.bootstrap_phase = Some(bootstrap_phase.clone());
                    job.active_peer_ratio_pct = active_peer_ratio_pct;
                    job.diagnostic_code = diagnostic.clone();
                    job.progress_pct = pct.min(100.0);
                    job.state = effective_state.clone();
                    job.queue_state = if effective_state == "error" {
                        "failed".to_string()
                    } else if effective_state == "paused" {
                        "paused".to_string()
                    } else if effective_state == "finished" {
                        "completed".to_string()
                    } else {
                        "running".to_string()
                    };
                    job.error = stats.error.clone();
                    job.status_detail = detail.clone();
                })
            };

            if let Ok(job) = update {
                app_state::emit_job_update(&app_handle, &job);
            }

            if matches!(effective_state.as_str(), "paused" | "finished" | "error") {
                break;
            }
        }

        TORRENT_WATCHERS.lock().await.remove(&job_id);
        let _ = app_state::persist_jobs();
        if !cancel_token.is_cancelled() {
            let _ = job_service::on_job_ended(&app_handle, &job_id).await;
        }
    });
}

async fn add_or_resume_torrent(
    source: &str,
    output_dir: &str,
    session: Arc<Session>,
) -> Result<(usize, Arc<librqbit::ManagedTorrent>), String> {
    let add_torrent = if source.starts_with("magnet:")
        || source.starts_with("http:")
        || source.starts_with("https:")
    {
        AddTorrent::from_url(source)
    } else {
        let contents = std::fs::read(source)
            .map_err(|e| format!("Falha lendo arquivo .torrent: {}", e))?;
        AddTorrent::from_bytes(contents)
    };

    let response = session
        .add_torrent(
            add_torrent,
            Some(AddTorrentOptions {
                paused: false,
                overwrite: true,
                output_folder: Some(output_dir.to_string()),
                peer_limit: Some(TORRENT_PEER_LIMIT),
                force_tracker_interval: Some(TORRENT_FORCE_TRACKER_INTERVAL),
                trackers: Some(
                    EXTRA_PUBLIC_TRACKERS
                        .iter()
                        .map(|tracker| tracker.to_string())
                        .collect(),
                ),
                peer_opts: Some(PeerConnectionOptions {
                    connect_timeout: Some(TORRENT_CONNECT_TIMEOUT),
                    read_write_timeout: Some(TORRENT_RW_TIMEOUT),
                    keep_alive_interval: Some(TORRENT_KEEPALIVE),
                }),
                ..Default::default()
            }),
        )
        .await
        .map_err(|e| format!("Erro adicionando torrent: {}", e))?;

    let (torrent_id, handle) = match response {
        AddTorrentResponse::Added(id, handle) => (id, handle),
        AddTorrentResponse::AlreadyManaged(id, handle) => (id, handle),
        AddTorrentResponse::ListOnly(_) => {
            return Err("Torrent retornou apenas listagem".to_string());
        }
    };

    if handle.is_paused() {
        session
            .unpause(&handle)
            .await
            .map_err(|e| format!("Falha retomando torrent: {}", e))?;
    }

    Ok((torrent_id, handle))
}

#[tauri::command]
pub async fn start_torrent(
    source: String,
    output_dir: Option<String>,
    enqueue: Option<bool>,
    app_handle: AppHandle,
) -> Result<PersistedJob, String> {
    let base_output_dir = app_state::resolve_download_dir(output_dir)?;
    let queue_requested = job_service::should_enqueue(enqueue)?;
    let waiting_for_metadata = source_needs_metadata(&source);
    let inferred_name = infer_torrent_name(&source);
    let resolved_output_dir = job_service::validate_destination_available(&source, &base_output_dir, &inferred_name, None)?;
    let now = now_millis();
    let job = PersistedJob {
        id: app_state::next_job_id("torrent"),
        job_type: "torrent".to_string(),
        source,
        name: inferred_name,
        destination: resolved_output_dir,
        total_bytes: 0,
        downloaded_bytes: 0,
        upload_speed: 0.0,
        download_speed: 0.0,
        peers: 0,
        progress_pct: 0.0,
        state: if queue_requested {
            "queued".to_string()
        } else {
            "connecting".to_string()
        },
        queue_state: if queue_requested {
            "queued".to_string()
        } else {
            "running".to_string()
        },
        supports_ranges: false,
        connections: 0,
        created_at: now,
        updated_at: now,
        error: None,
        torrent_id: None,
        status_detail: Some(if queue_requested {
            "Aguardando vaga na fila".to_string()
        } else if waiting_for_metadata {
            "Iniciando swarm e buscando metadata do magnet".to_string()
        } else {
            "Iniciando download e aquecendo peers".to_string()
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
        bootstrap_phase: Some(if waiting_for_metadata {
            "metadata".to_string()
        } else {
            "first-payload".to_string()
        }),
        active_peer_ratio_pct: None,
        diagnostic_code: None,
    };

    let saved = app_state::save_job(job)?;
    info!(
        "torrent job created: id={} queued={} destination={} source={}",
        saved.id,
        queue_requested,
        saved.destination,
        saved.source
    );
    app_state::emit_job_update(&app_handle, &saved);
    if queue_requested {
        let _ = job_service::pump_queue(&app_handle).await?;
        Ok(saved)
    } else {
        resume_torrent(saved.id.clone(), app_handle).await
    }
}

#[tauri::command]
pub async fn pause_torrent(job_id: String, app_handle: AppHandle) -> Result<(), String> {
    let job = app_state::get_job(&job_id).ok_or_else(|| format!("Job {job_id} nao encontrado"))?;
    if job.queue_state == "queued" {
        return Err("Torrents enfileirados ainda nao iniciaram; use cancelar".to_string());
    }
    let torrent_id = job
        .torrent_id
        .ok_or_else(|| "Esse job ainda nao possui torrent_id".to_string())?;

    let session = get_or_init_session(&job.destination).await?;
    let handle = session
        .get(TorrentIdOrHash::from(torrent_id))
        .ok_or_else(|| format!("Torrent {} nao encontrado na sessao", torrent_id))?;

    session
        .pause(&handle)
        .await
        .map_err(|e| format!("Falha pausando torrent: {}", e))?;
    info!("pause requested for torrent job {}", job_id);
    stop_watcher(&job_id).await;

    let updated = app_state::update_job(&job_id, |job| {
        job.state = "paused".to_string();
        job.queue_state = "paused".to_string();
        job.download_speed = 0.0;
        job.upload_speed = 0.0;
        job.download_speed_5s = 0.0;
        job.upload_speed_5s = 0.0;
        job.eta_seconds = None;
        job.status_detail = Some("Torrent pausado".to_string());
        job.diagnostic_code = Some("paused".to_string());
    })?;
    app_state::emit_job_update(&app_handle, &updated);
    let _ = job_service::pump_queue(&app_handle).await?;
    Ok(())
}

#[tauri::command]
pub async fn resume_torrent(job_id: String, app_handle: AppHandle) -> Result<PersistedJob, String> {
    let job = app_state::get_job(&job_id).ok_or_else(|| format!("Job {job_id} nao encontrado"))?;
    if job.job_type != "torrent" {
        return Err("O job informado nao e um torrent".to_string());
    }

    let running_jobs = competing_running_jobs(&job.queue_state, app_state::running_jobs_count());
    if running_jobs as u64 >= app_state::max_concurrent_jobs()? {
        let queued = app_state::update_job(&job_id, |job| {
            job.state = "queued".to_string();
            job.queue_state = "queued".to_string();
            job.error = None;
            job.download_speed = 0.0;
            job.upload_speed = 0.0;
            job.download_speed_5s = 0.0;
            job.download_speed_30s = 0.0;
            job.upload_speed_5s = 0.0;
            job.upload_speed_30s = 0.0;
            job.eta_seconds = None;
            job.status_detail = Some("Aguardando vaga para retomar torrent".to_string());
        })?;

        app_state::emit_job_update(&app_handle, &queued);
        return Ok(queued);
    }

    let session = get_or_init_session(&job.destination).await?;
    info!("resume requested for torrent job {}", job_id);
    let waiting_for_metadata = source_needs_metadata(&job.source);
    let (torrent_id, handle) = match job
        .torrent_id
        .and_then(|torrent_id| session.get(TorrentIdOrHash::from(torrent_id)).map(|handle| (torrent_id, handle)))
    {
        Some((torrent_id, handle)) => {
            session
                .unpause(&handle)
                .await
                .map_err(|e| format!("Falha retomando torrent: {}", e))?;
            (torrent_id, handle)
        }
        None => add_or_resume_torrent(&job.source, &job.destination, session.clone()).await?,
    };

    let updated = app_state::update_job(&job_id, |job| {
        job.torrent_id = Some(torrent_id);
        job.state = "connecting".to_string();
        job.queue_state = "running".to_string();
        job.error = None;
        job.status_detail = Some(if waiting_for_metadata {
            "Retomando swarm e buscando metadata do magnet".to_string()
        } else {
            "Retomando download e reconectando peers uteis".to_string()
        });
        job.bootstrap_phase = Some(if waiting_for_metadata {
            "metadata".to_string()
        } else {
            "first-payload".to_string()
        });
        job.diagnostic_code = if waiting_for_metadata {
            Some("metadata-pending".to_string())
        } else {
            None
        };
    })?;
    app_state::emit_job_update(&app_handle, &updated);
    spawn_watcher(job_id, torrent_id, handle, session, app_handle);
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::competing_running_jobs;

    #[test]
    fn immediate_torrent_start_does_not_count_itself() {
        assert_eq!(competing_running_jobs("running", 1), 0);
        assert_eq!(competing_running_jobs("running", 2), 1);
    }

    #[test]
    fn paused_or_queued_torrents_do_not_change_running_count() {
        assert_eq!(competing_running_jobs("paused", 2), 2);
        assert_eq!(competing_running_jobs("queued", 2), 2);
    }
}

#[tauri::command]
pub async fn cancel_torrent(
    job_id: String,
    delete_files: Option<bool>,
    app_handle: AppHandle,
) -> Result<(), String> {
    let job = app_state::get_job(&job_id).ok_or_else(|| format!("Job {job_id} nao encontrado"))?;
    info!("cancel requested for torrent job {}", job_id);
    stop_watcher(&job_id).await;
    if let Some(torrent_id) = job.torrent_id {
        if let Ok(session) = get_or_init_session(&job.destination).await {
            if let Err(e) = session
                .delete(TorrentIdOrHash::from(torrent_id), delete_files.unwrap_or(false))
                .await
            {
                warn!("session.delete failed for torrent {}: {} (proceeding with removal)", torrent_id, e);
            }
        }
    } else {
        warn!("torrent cancel without active torrent handle: {}", job_id);
    }
    if delete_files.unwrap_or(false) {
        let path = PathBuf::from(&job.destination);
        if path.exists() {
            let _ = fs::remove_dir_all(path);
        }
    }
    app_state::remove_job(&job_id)?;
    app_state::emit_job_removed(&app_handle, &job_id);
    let _ = job_service::pump_queue(&app_handle).await?;
    Ok(())
}
