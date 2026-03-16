import type { PersistedJob } from '../types';
import { FolderIcon, MagnetIcon, TrashIcon, XIcon } from './Icons';
import { useDialogA11y } from '../hooks/useDialogA11y';

interface CancelJobModalProps {
  job: PersistedJob;
  deleteFiles: boolean;
  pending: boolean;
  onDeleteFilesChange: (value: boolean) => void;
  onConfirm: () => void;
  onClose: () => void;
}

export function CancelJobModal({
  job,
  deleteFiles,
  pending,
  onDeleteFilesChange,
  onConfirm,
  onClose,
}: CancelJobModalProps) {
  const isTorrent = job.job_type === 'torrent';
  const { titleId } = useDialogA11y({ open: true, onClose });

  return (
    <div className="modal-overlay" onClick={() => !pending && onClose()}>
      <div className="modal-content cancel-modal" role="dialog" aria-modal="true" aria-labelledby={titleId} onClick={(event) => event.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title-row">
            <span className="modal-icon danger">{isTorrent ? <MagnetIcon /> : <XIcon />}</span>
            <div>
              <h2 id={titleId}>Cancelar download</h2>
              <span className="modal-subtitle">Essa acao interrompe o job atual imediatamente.</span>
            </div>
          </div>
          <button className="modal-close" type="button" aria-label="Fechar confirmacao" onClick={onClose} disabled={pending}><XIcon /></button>
        </div>

        <div className="modal-body cancel-modal-body">
          <div className="cancel-job-card">
            <strong>{job.name || job.source}</strong>
            <span>{isTorrent ? 'Torrent' : 'Download HTTP'} em andamento</span>
            <small title={job.destination}>{job.destination}</small>
          </div>

          <div className="preview-inspection danger-surface">
            <div className="inspection-row">
              <strong>O que vai acontecer</strong>
              <span>{isTorrent ? 'Sessao e swarm serao encerrados' : 'Transferencia HTTP sera interrompida'}</span>
            </div>
            <p className="inspection-muted">
              O job sera removido da lista. Se voce marcar a opcao abaixo, os arquivos ja baixados tambem serao apagados do disco.
            </p>
          </div>

          <label className="toggle-field danger-toggle">
            <input type="checkbox" checked={deleteFiles} onChange={(event) => onDeleteFilesChange(event.target.checked)} disabled={pending} />
            <span className="toggle-copy toggle-copy-rich">
              <strong>Excluir arquivos baixados</strong>
              <small>
                {isTorrent
                  ? 'Remove a pasta e os arquivos ja gravados por este torrent.'
                  : 'Remove o arquivo parcial ja salvo no destino.'}
              </small>
            </span>
          </label>

          <div className="danger-note">
            <FolderIcon width="16" height="16" />
            <span>Use a exclusao apenas se tiver certeza de que nao quer aproveitar o progresso atual depois.</span>
          </div>
        </div>

        <div className="modal-footer">
          <div className="modal-footer-note">{deleteFiles ? 'Os arquivos parciais tambem serao removidos.' : 'Os arquivos ja baixados serao preservados.'}</div>
          <button className="toolbar-btn secondary" type="button" onClick={onClose} disabled={pending}>Voltar</button>
          <button className="toolbar-btn danger-btn" type="button" onClick={onConfirm} disabled={pending}>
            <TrashIcon width="16" height="16" /> {pending ? 'Cancelando…' : 'Confirmar cancelamento'}
          </button>
        </div>
      </div>
    </div>
  );
}
