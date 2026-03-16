import type {
  AppSettings,
  AppSnapshot,
  DestinationInspection,
  PersistedJob,
  SourcePreview,
} from './types';

async function invokeCommand<T>(command: string, payload?: Record<string, unknown>) {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(command, payload);
}

export function listJobs() {
  return invokeCommand<AppSnapshot>('list_jobs');
}

export function saveSettings(settings: AppSettings) {
  return invokeCommand<AppSettings>('save_settings', { settings });
}

export function clearCompletedJobs() {
  return invokeCommand<number>('clear_completed_jobs');
}

export function processQueue() {
  return invokeCommand<number>('process_queue');
}

export function retryJob(jobId: string) {
  return invokeCommand<PersistedJob>('retry_job', { jobId });
}

export function scanSource(source: string) {
  return invokeCommand<SourcePreview>('scan_source', { source });
}

export function inspectDestination(source: string, outputDir: string, filename: string, excludeJobId?: string) {
  return invokeCommand<DestinationInspection>('inspect_destination', {
    source,
    outputDir,
    filename,
    excludeJobId: excludeJobId ?? null,
  });
}

export function startDownload(params: {
  url: string;
  connections: number;
  outputDir: string;
  filenameOverride?: string | null;
  enqueue?: boolean;
}) {
  return invokeCommand<PersistedJob>('start_download', params);
}

export function pauseDownload(jobId: string) {
  return invokeCommand('pause_download', { jobId });
}

export function cancelDownload(jobId: string, deleteFiles = false) {
  return invokeCommand('cancel_download', { jobId, deleteFiles });
}

export function resumeDownload(jobId: string) {
  return invokeCommand<PersistedJob>('resume_download', { jobId });
}

export function startTorrent(params: {
  source: string;
  outputDir: string;
  enqueue?: boolean;
}) {
  return invokeCommand<PersistedJob>('start_torrent', params);
}

export function pauseTorrent(jobId: string) {
  return invokeCommand('pause_torrent', { jobId });
}

export function cancelTorrent(jobId: string, deleteFiles = false) {
  return invokeCommand('cancel_torrent', { jobId, deleteFiles });
}

export function resumeTorrent(jobId: string) {
  return invokeCommand<PersistedJob>('resume_torrent', { jobId });
}

export function openJobFolder(jobId: string) {
  return invokeCommand<void>('open_job_folder', { jobId });
}

export function openJobFile(jobId: string) {
  return invokeCommand<void>('open_job_file', { jobId });
}

export function removeJobEntry(jobId: string) {
  return invokeCommand<void>('remove_job_entry', { jobId });
}

