import { describe, expect, it } from 'vitest';
import { groupJobs, isDownloadableUrl, summarizeJobs } from './selectors';
import type { PersistedJob } from './types';

function makeJob(overrides: Partial<PersistedJob>): PersistedJob {
  return {
    id: overrides.id ?? 'job-1',
    job_type: overrides.job_type ?? 'http',
    source: overrides.source ?? 'https://example.com/file.iso',
    name: overrides.name ?? 'file.iso',
    destination: overrides.destination ?? 'C:/Downloads/file.iso',
    total_bytes: overrides.total_bytes ?? 100,
    downloaded_bytes: overrides.downloaded_bytes ?? 50,
    upload_speed: overrides.upload_speed ?? 0,
    download_speed: overrides.download_speed ?? 10,
    peers: overrides.peers ?? 0,
    progress_pct: overrides.progress_pct ?? 50,
    state: overrides.state ?? 'downloading',
    queue_state: overrides.queue_state ?? 'running',
    supports_ranges: overrides.supports_ranges ?? true,
    connections: overrides.connections ?? 4,
    created_at: overrides.created_at ?? 1,
    updated_at: overrides.updated_at ?? 1,
    error: overrides.error ?? null,
    torrent_id: overrides.torrent_id ?? null,
    status_detail: overrides.status_detail ?? null,
    download_speed_5s: overrides.download_speed_5s ?? 0,
    download_speed_30s: overrides.download_speed_30s ?? 0,
    upload_speed_5s: overrides.upload_speed_5s ?? 0,
    upload_speed_30s: overrides.upload_speed_30s ?? 0,
    peak_download_speed: overrides.peak_download_speed ?? 0,
    peak_upload_speed: overrides.peak_upload_speed ?? 0,
    eta_seconds: overrides.eta_seconds ?? null,
    queued_peers: overrides.queued_peers ?? 0,
    connecting_peers: overrides.connecting_peers ?? 0,
    seen_peers: overrides.seen_peers ?? 0,
    dead_peers: overrides.dead_peers ?? 0,
    not_needed_peers: overrides.not_needed_peers ?? 0,
    steals: overrides.steals ?? 0,
    metadata_resolved: overrides.metadata_resolved ?? false,
    metadata_acquired_at: overrides.metadata_acquired_at ?? null,
    first_payload_at: overrides.first_payload_at ?? null,
    time_to_metadata_ms: overrides.time_to_metadata_ms ?? null,
    time_to_first_payload_ms: overrides.time_to_first_payload_ms ?? null,
    average_piece_download_ms: overrides.average_piece_download_ms ?? null,
    bootstrap_phase: overrides.bootstrap_phase ?? null,
    active_peer_ratio_pct: overrides.active_peer_ratio_pct ?? null,
    diagnostic_code: overrides.diagnostic_code ?? null,
  };
}

describe('selectors', () => {
  it('detects downloadable urls', () => {
    expect(isDownloadableUrl('https://example.com/file.zip')).toBe(true);
    expect(isDownloadableUrl('ftp://example.com/file.zip')).toBe(false);
    expect(isDownloadableUrl('not-a-url')).toBe(false);
  });

  it('groups jobs by queue state and tab', () => {
    const sections = groupJobs([
      makeJob({ id: 'queued', queue_state: 'queued', state: 'queued' }),
      makeJob({ id: 'running', updated_at: 20 }),
      makeJob({ id: 'done', queue_state: 'completed', state: 'finished', updated_at: 10 }),
      makeJob({ id: 'torrent', job_type: 'torrent', queue_state: 'failed', state: 'error', updated_at: 15 }),
    ], 'all');

    expect(sections.map(section => section.key)).toEqual(['queued', 'running', 'failed', 'completed']);
    expect(sections[1]?.jobs[0]?.id).toBe('running');
  });

  it('shows completed tab with completed and seeding jobs only', () => {
    const sections = groupJobs([
      makeJob({ id: 'done', queue_state: 'completed', state: 'finished', updated_at: 10 }),
      makeJob({ id: 'seed', queue_state: 'running', state: 'seeding', job_type: 'torrent', updated_at: 11 }),
      makeJob({ id: 'active', queue_state: 'running', state: 'downloading', updated_at: 12 }),
    ], 'completed');

    expect(sections).toHaveLength(1);
    expect(sections[0]?.key).toBe('completed');
    expect(sections[0]?.jobs.map((job) => job.id)).toEqual(['seed', 'done']);
  });

  it('summarizes queue and transfer counts', () => {
    const summary = summarizeJobs([
      makeJob({ id: 'one', queue_state: 'running', upload_speed: 2 }),
      makeJob({ id: 'two', queue_state: 'queued', state: 'queued', download_speed: 4 }),
      makeJob({ id: 'three', queue_state: 'failed', state: 'error', download_speed: 8 }),
      makeJob({ id: 'four', queue_state: 'completed', state: 'finished', download_speed: 1 }),
      makeJob({ id: 'five', queue_state: 'running', state: 'seeding', job_type: 'torrent', download_speed: 3 }),
    ], job => job.download_speed);

    expect(summary.activeCount).toBe(2);
    expect(summary.queuedCount).toBe(1);
    expect(summary.failedCount).toBe(1);
    expect(summary.completedCount).toBe(2);
    expect(summary.downloadSpeed).toBe(26);
    expect(summary.uploadSpeed).toBe(2);
  });
});
