import { useState, useRef, useEffect } from 'react';
import { bootstrapPhaseLabel, diagnosticLabel, fmt, fmtEtaSeconds, shortenPath, statusLabel } from '../format';
import type { PersistedJob } from '../types';
import { GlobeIcon, MagnetIcon, PauseIcon, PlayIcon, XIcon, FolderOpenIcon, MoreVerticalIcon, FileIcon, TrashIcon } from './Icons';

interface JobCardProps {
  job: PersistedJob;
  speed: number;
  etaSeconds: number | null;
  onPause: (job: PersistedJob) => void;
  onResume: (job: PersistedJob) => void;
  onCancel: (job: PersistedJob) => void;
  onOpenFolder: (job: PersistedJob) => void;
  onOpenFile: (job: PersistedJob) => void;
  onRemove: (job: PersistedJob) => void;
}

export function JobCard({ job, speed, etaSeconds, onPause, onResume, onCancel, onOpenFolder, onOpenFile, onRemove }: JobCardProps) {
  const [showDropdown, setShowDropdown] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    function handleClickOutside(event: MouseEvent) {
      if (dropdownRef.current && !dropdownRef.current.contains(event.target as Node)) {
        setShowDropdown(false);
      }
    }
    document.addEventListener('mousedown', handleClickOutside);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
    };
  }, []);

  const close = () => setShowDropdown(false);

  const progress = job.total_bytes > 0 ? Math.min(job.progress_pct, 100) : 0;
  const canPause = job.queue_state === 'running' && ['downloading', 'connecting', 'seeding'].includes(job.state);
  const canResume = ['queued', 'paused', 'failed', 'canceled'].includes(job.queue_state);
  const canCancel = ['queued', 'running', 'paused'].includes(job.queue_state);
  const canRemove = ['completed', 'failed', 'canceled'].includes(job.queue_state);
  const canOpenFile = job.job_type === 'http' && job.queue_state === 'completed';
  const sizeLabel = job.total_bytes > 0 ? `${fmt(job.downloaded_bytes)} / ${fmt(job.total_bytes)}` : fmt(job.downloaded_bytes);

  const statusHint = job.error
    ?? job.status_detail
    ?? (job.queue_state === 'completed'
      ? 'Transferencia pronta no destino final.'
      : job.queue_state === 'queued'
        ? 'Aguardando vaga na fila.'
        : 'Sem detalhes adicionais.');

  const detailBits = job.job_type === 'torrent'
    ? [
        job.peers > 0 || job.queue_state === 'running' ? `Peers ${job.peers}` : '',
        job.upload_speed > 0 || job.state === 'seeding' ? `Upload ${fmt(job.upload_speed)}/s` : '',
        bootstrapPhaseLabel(job.bootstrap_phase) ? `Fase ${bootstrapPhaseLabel(job.bootstrap_phase)}` : '',
        diagnosticLabel(job.diagnostic_code),
      ]
    : [
        job.supports_ranges ? `${job.connections} conexoes` : 'Sem resume',
        etaSeconds ? `ETA ${fmtEtaSeconds(etaSeconds)}` : '',
      ];

  const resumeTitle = job.queue_state === 'queued'
    ? 'Tentar iniciar agora'
    : job.queue_state === 'failed'
      ? 'Tentar novamente'
      : 'Retomar';

  return (
    <article className={`download-card ${job.job_type === 'torrent' ? 'torrent-card' : 'http-card'} queue-${job.queue_state}`}>
      <div className="card-grid">
        <div className="job-primary">
          <div className="job-name-row">
            <span className={`job-kind ${job.job_type}`}>
              {job.job_type === 'torrent' ? <MagnetIcon width="16" height="16" /> : <GlobeIcon width="16" height="16" />}
              {job.job_type === 'torrent' ? 'Torrent' : 'HTTP'}
            </span>
            <div className="job-name" title={job.source}>{job.name || job.source}</div>
          </div>
          <div className="job-subline" title={job.destination}>{shortenPath(job.destination)}</div>
        </div>

        <div className="job-status-col">
          <span className={`job-state-badge state-${job.queue_state}`}>{statusLabel(job)}</span>
          <span className="job-status-hint">{statusHint}</span>
        </div>

        <div className="job-progress-col">
          <div className="progress-info">
            <span className="progress-text">{Math.round(progress)}%</span>
            <span className="progress-meta">{sizeLabel}</span>
          </div>
          <div
            className="progress-bar-container"
            role="progressbar"
            aria-label={`Progresso de ${job.name || job.source}`}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(progress)}
            aria-valuetext={`${Math.round(progress)} por cento`}
          >
            <div className="progress-fill" style={{ width: `${progress}%` }} />
          </div>
        </div>

        <div className="job-speed">
          <span className="job-speed-main">{speed > 0 ? `${fmt(speed)}/s` : sizeLabel}</span>
          <span className="job-speed-sub">{detailBits.filter(Boolean).join(' • ') || 'Aguardando atividade de transferencia'}</span>
        </div>

        <div className="job-actions">
          <div className="job-actions-dropdown" ref={dropdownRef}>
            <button
              type="button"
              aria-label="Mais acoes"
              aria-haspopup="menu"
              aria-expanded={showDropdown}
              onClick={() => setShowDropdown(!showDropdown)}
              title="Acoes"
            >
              <MoreVerticalIcon width="16" height="16" />
            </button>

            {showDropdown && (
              <div className="dropdown-menu" role="menu">
                {canOpenFile && (
                  <button type="button" className="dropdown-item" role="menuitem" onClick={() => { onOpenFile(job); close(); }}>
                    <FileIcon width="15" height="15" />
                    Abrir arquivo
                  </button>
                )}
                <button type="button" className="dropdown-item" role="menuitem" onClick={() => { onOpenFolder(job); close(); }}>
                  <FolderOpenIcon width="15" height="15" />
                  Abrir pasta
                </button>

                {canPause && (
                  <button type="button" className="dropdown-item" role="menuitem" onClick={() => { onPause(job); close(); }}>
                    <PauseIcon width="15" height="15" />
                    Pausar
                  </button>
                )}

                {canResume && (
                  <button type="button" className="dropdown-item" role="menuitem" onClick={() => { onResume(job); close(); }}>
                    <PlayIcon width="15" height="15" />
                    {resumeTitle}
                  </button>
                )}

                {canCancel && (
                  <button type="button" className="dropdown-item destructive" role="menuitem" onClick={() => { onCancel(job); close(); }}>
                    <XIcon width="15" height="15" />
                    Cancelar
                  </button>
                )}

                {canRemove && (
                  <button type="button" className="dropdown-item destructive" role="menuitem" onClick={() => { onRemove(job); close(); }}>
                    <TrashIcon width="15" height="15" />
                    Excluir da lista
                  </button>
                )}
              </div>
            )}
          </div>
        </div>
      </div>
    </article>
  );
}

