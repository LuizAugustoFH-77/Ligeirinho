import type { PersistedJob } from './types';

export function fmt(bytes: number) {
  if (!bytes) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / 1024 ** i).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function shortenPath(path: string) {
  if (path.length <= 40) return path;
  return `...${path.slice(path.length - 37)}`;
}

export function fmtDurationMs(value: number | null) {
  if (!value || value <= 0) return '-';
  if (value < 1000) return `${Math.round(value)} ms`;
  const seconds = value / 1000;
  if (seconds < 60) return `${seconds.toFixed(1)} s`;
  const minutes = Math.floor(seconds / 60);
  const remaining = Math.round(seconds % 60);
  return `${minutes}m ${remaining}s`;
}

export function fmtEtaSeconds(value: number | null) {
  if (!value || value <= 0) return '';
  const minutes = Math.floor(value / 60);
  const seconds = value % 60;
  return minutes > 0 ? `${minutes}m ${seconds}s` : `${seconds}s`;
}

export function statusLabel(job: PersistedJob) {
  if (job.queue_state === 'queued') return 'Na fila';
  if (job.queue_state === 'failed') return 'Com problema';
  if (job.queue_state === 'completed') {
    return job.state === 'seeding' ? 'Semeando' : 'Concluido';
  }

  switch (job.state) {
    case 'queued':
      return 'Na fila';
    case 'connecting':
      return 'Conectando';
    case 'downloading':
      return 'Baixando';
    case 'paused':
      return 'Pausado';
    case 'finished':
      return 'Concluido';
    case 'error':
      return 'Erro';
    case 'canceled':
      return 'Cancelado';
    case 'seeding':
      return 'Semeando';
    default:
      return job.state;
  }
}

export function diagnosticLabel(code: string | null) {
  switch (code) {
    case 'starting':
      return 'Aquecendo conexoes';
    case 'healthy':
      return 'Saude do swarm boa';
    case 'few-live-peers':
      return 'Poucos peers ativos';
    case 'handshake-bottleneck':
      return 'Handshake limitando';
    case 'weak-swarm':
      return 'Swarm fraco';
    case 'metadata-no-peers':
      return 'Sem peers para metadata';
    case 'metadata-pending':
      return 'Metadata pendente';
    case 'low-throughput-with-queue':
      return 'Fila existe, taxa baixa';
    case 'speed-falling':
      return 'Velocidade caiu';
    case 'paused':
      return 'Pausado';
    case 'seeding':
      return 'Semeando';
    case 'error':
      return 'Erro no torrent';
    case 'canceled':
      return 'Cancelado';
    default:
      return code ?? '';
  }
}

export function bootstrapPhaseLabel(code: string | null) {
  switch (code) {
    case 'metadata':
      return 'metadata';
    case 'first-payload':
      return 'primeiras pecas';
    case 'stabilizing':
      return 'estabilizando';
    case 'steady':
      return 'cruzeiro';
    default:
      return code ?? '';
  }
}
