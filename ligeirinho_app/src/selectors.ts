import type { PersistedJob, Tab } from './types';

export interface JobSection {
  key: string;
  title: string;
  jobs: PersistedJob[];
  tone?: 'neutral' | 'warning' | 'danger' | 'success';
}

export function isDownloadableUrl(text: string): boolean {
  try {
    const url = new URL(text.trim());
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return false;
    return url.pathname.length > 1;
  } catch {
    return false;
  }
}

export function matchesTab(job: PersistedJob, tab: Tab) {
  if (tab === 'completed') return job.queue_state === 'completed' || job.state === 'seeding';
  if (tab === 'http') return job.job_type === 'http';
  if (tab === 'torrents') return job.job_type === 'torrent';
  return true;
}

export function sortJobs(jobs: PersistedJob[]) {
  return [...jobs].sort((left, right) => right.updated_at - left.updated_at);
}

export function groupJobs(jobs: PersistedJob[], tab: Tab): JobSection[] {
  const filtered = sortJobs(jobs).filter(job => matchesTab(job, tab));

  if (tab === 'completed') {
    return filtered.length > 0
      ? [{ key: 'completed', title: 'Concluidos', jobs: filtered, tone: 'success' }]
      : [];
  }

  const groups: Record<string, PersistedJob[]> = {
    queued: [],
    running: [],
    paused: [],
    completed: [],
    failed: [],
    canceled: [],
  };

  filtered.forEach(job => {
    const key = job.queue_state in groups ? job.queue_state : 'failed';
    groups[key].push(job);
  });

  const sections: JobSection[] = [
    { key: 'queued', title: 'Na fila', jobs: groups.queued },
    { key: 'running', title: 'Ativos', jobs: groups.running },
    { key: 'paused', title: 'Pausados', jobs: groups.paused, tone: 'warning' },
    { key: 'failed', title: 'Com problema', jobs: groups.failed, tone: 'danger' },
    { key: 'canceled', title: 'Cancelados', jobs: groups.canceled, tone: 'neutral' },
    { key: 'completed', title: 'Concluidos', jobs: groups.completed, tone: 'success' },
  ];

  return sections.filter(section => section.jobs.length > 0);
}

export function summarizeJobs(jobs: PersistedJob[], resolveSpeed: (job: PersistedJob) => number) {
  return jobs.reduce(
    (summary, job) => {
      if (job.queue_state === 'running') summary.activeCount += 1;
      if (job.queue_state === 'queued') summary.queuedCount += 1;
      if (job.queue_state === 'failed') summary.failedCount += 1;
      if (job.queue_state === 'completed' || job.state === 'seeding') summary.completedCount += 1;
      summary.downloadSpeed += resolveSpeed(job);
      summary.uploadSpeed += job.upload_speed;
      return summary;
    },
    {
      activeCount: 0,
      queuedCount: 0,
      failedCount: 0,
      completedCount: 0,
      downloadSpeed: 0,
      uploadSpeed: 0,
    },
  );
}
