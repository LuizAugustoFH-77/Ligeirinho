export type Tab = 'all' | 'http' | 'torrents' | 'completed';
export type JobType = 'http' | 'torrent';
export type JobState =
  | 'queued'
  | 'connecting'
  | 'downloading'
  | 'paused'
  | 'finished'
  | 'error'
  | 'canceled'
  | 'seeding';

export type QueueState = 'queued' | 'running' | 'paused' | 'completed' | 'failed' | 'canceled';

export interface FilePreviewEntry {
  name: string;
  size: number;
  index: number;
}

export interface SourcePreview {
  source_type: JobType;
  total_size: number;
  file_count: number;
  files: FilePreviewEntry[];
  source: string;
  name: string;
  supports_ranges: boolean;
}

export interface PersistedJob {
  id: string;
  job_type: JobType;
  source: string;
  name: string;
  destination: string;
  total_bytes: number;
  downloaded_bytes: number;
  upload_speed: number;
  download_speed: number;
  peers: number;
  progress_pct: number;
  state: JobState;
  queue_state: QueueState;
  supports_ranges: boolean;
  connections: number;
  created_at: number;
  updated_at: number;
  error: string | null;
  torrent_id: number | null;
  status_detail: string | null;
  download_speed_5s: number;
  download_speed_30s: number;
  upload_speed_5s: number;
  upload_speed_30s: number;
  peak_download_speed: number;
  peak_upload_speed: number;
  eta_seconds: number | null;
  queued_peers: number;
  connecting_peers: number;
  seen_peers: number;
  dead_peers: number;
  not_needed_peers: number;
  steals: number;
  metadata_resolved: boolean;
  metadata_acquired_at: number | null;
  first_payload_at: number | null;
  time_to_metadata_ms: number | null;
  time_to_first_payload_ms: number | null;
  average_piece_download_ms: number | null;
  bootstrap_phase: string | null;
  active_peer_ratio_pct: number | null;
  diagnostic_code: string | null;
}

export interface AppSettings {
  default_download_dir: string;
  default_connections: number;
  max_concurrent_jobs: number;
  queue_new_jobs_by_default: boolean;
  open_on_complete: boolean;
  keep_seeding: boolean;
  auto_clear_finished: boolean;
  clipboard_monitoring: boolean;
  theme: 'light' | 'dark' | 'system';
}

export interface AppSnapshot {
  jobs: PersistedJob[];
  settings: AppSettings;
}

export interface ToastMessage {
  id: number;
  text: string;
  type: 'info' | 'success' | 'error';
}

export interface DestinationInspection {
  destination: string;
  file_exists: boolean;
  duplicate_source: boolean;
  duplicate_destination: boolean;
  creates_torrent_subdir: boolean;
}

export interface CancelDialogState {
  job: PersistedJob | null;
  deleteFiles: boolean;
  pending: boolean;
 }
