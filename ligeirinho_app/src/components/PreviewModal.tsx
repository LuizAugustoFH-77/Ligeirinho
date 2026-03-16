import type { DestinationInspection, SourcePreview } from '../types';
import { fmt } from '../format';
import { DownloadIcon, FileIcon, FolderIcon, XIcon } from './Icons';
import { useDialogA11y } from '../hooks/useDialogA11y';

interface PreviewModalProps {
  preview: SourcePreview;
  filename: string;
  outputDir: string;
  connections: number;
  enqueue: boolean;
  inspection: DestinationInspection | null;
  inspectionPending: boolean;
  confirmDisabledReason: string | null;
  onFilenameChange: (value: string) => void;
  onOutputDirChange: (value: string) => void;
  onConnectionsChange: (value: number) => void;
  onEnqueueChange: (value: boolean) => void;
  onChooseDir: () => void;
  onClose: () => void;
  onConfirm: () => void;
}

export function PreviewModal(props: PreviewModalProps) {
  const {
    preview,
    filename,
    outputDir,
    connections,
    enqueue,
    inspection,
    inspectionPending,
    confirmDisabledReason,
    onFilenameChange,
    onOutputDirChange,
    onConnectionsChange,
    onEnqueueChange,
    onChooseDir,
    onClose,
    onConfirm,
  } = props;

  const warnings = [
    inspection?.file_exists ? 'Ja existe um arquivo no destino informado.' : null,
    inspection?.duplicate_source ? 'Essa mesma fonte ja foi adicionada anteriormente.' : null,
    inspection?.duplicate_destination ? 'Ja existe outro job usando esse destino.' : null,
  ].filter(Boolean) as string[];

  const isTorrent = preview.source_type === 'torrent';
  const canConfirm = !confirmDisabledReason;
  const { titleId } = useDialogA11y({ open: true, onClose });

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal-content" role="dialog" aria-modal="true" aria-labelledby={titleId} onClick={event => event.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title-row">
            <span className="modal-icon">{preview.source_type === 'torrent' ? 'TOR' : 'HTTP'}</span>
            <div>
              <h2 id={titleId}>{preview.name}</h2>
              <span className="modal-subtitle">
                {preview.source_type === 'torrent' ? 'Torrent' : 'Download HTTP'}
                {preview.supports_ranges ? ' • Resume disponivel' : ''}
                {preview.total_size > 0 ? ` • ${fmt(preview.total_size)}` : ''}
              </span>
            </div>
          </div>
          <button className="modal-close" type="button" aria-label="Fechar preview" onClick={onClose}><XIcon /></button>
        </div>

        <div className="modal-body">
          <div className="modal-form">
            {preview.source_type === 'http' && (
              <label className="modal-field">
                <span>Nome do arquivo</span>
                <input name="filename" autoComplete="off" value={filename} onChange={event => onFilenameChange(event.target.value)} spellCheck={false} />
              </label>
            )}

            <label className="modal-field">
              <span>{isTorrent ? 'Pasta base de destino' : 'Pasta de destino'}</span>
              <div className="field-inline">
                <input name="outputDir" autoComplete="off" value={outputDir} onChange={event => onOutputDirChange(event.target.value)} spellCheck={false} />
                <button className="toolbar-btn secondary icon-only" onClick={onChooseDir} type="button" aria-label="Selecionar pasta">
                  <FolderIcon />
                </button>
              </div>
              {isTorrent && (
                <small className="field-help">
                  Sera criada automaticamente uma subpasta com o nome do torrent dentro desta pasta.
                </small>
              )}
            </label>

            {preview.source_type === 'http' && (
              <label className="modal-field">
                <span>Conexoes paralelas</span>
                <input
                  type="number"
                  name="connections"
                  min={1}
                  max={32}
                  value={connections}
                  onChange={event => onConnectionsChange(Number(event.target.value))}
                />
              </label>
            )}

            <label className="toggle-field">
              <input type="checkbox" checked={enqueue} onChange={event => onEnqueueChange(event.target.checked)} />
              <span className="toggle-copy">Entrar na fila em vez de iniciar agora</span>
            </label>
          </div>

          <div className="preview-inspection">
            <div className="inspection-row">
              <strong>Destino final</strong>
               <span>{inspection?.destination ?? 'Calculando…'}</span>
            </div>
            {!preview.supports_ranges && preview.source_type === 'http' && (
              <p className="inspection-muted">
                Esse servidor nao anuncia suporte a resume. Se o download for pausado, ele volta do zero.
              </p>
            )}
            {isTorrent && (
              <p className="inspection-muted">
                O Explorer pode mostrar os arquivos com tamanho final desde o inicio. No Windows eles sao criados como arquivos esparsos, e o uso real em disco cresce conforme as pecas chegam.
              </p>
            )}
            {inspectionPending && <p className="inspection-muted">Verificando conflitos…</p>}
            {warnings.length > 0 && (
              <div className="inspection-warning">
                {warnings.map(warning => <p key={warning}>{warning}</p>)}
              </div>
            )}
          </div>

          {preview.files.length > 0 ? (
            <>
              <div className="file-list-header">
                <span>{preview.file_count} arquivo{preview.file_count !== 1 ? 's' : ''}</span>
                <span>{fmt(preview.total_size)}</span>
              </div>
              <div className="file-list">
                {preview.files.map(file => (
                  <div key={`${file.index}-${file.name}`} className="file-list-item">
                    <div className="file-list-icon"><FileIcon /></div>
                    <span className="file-list-name">{file.name}</span>
                    <span className="file-list-size">{fmt(file.size)}</span>
                  </div>
                ))}
              </div>
            </>
          ) : (
            <div className="modal-empty">
              {preview.source_type === 'torrent'
                ? <p>Magnet link: a lista de arquivos aparecera quando os metadados chegarem.</p>
                : <p>Nenhum arquivo disponivel para preview.</p>}
            </div>
          )}
        </div>

        <div className="modal-footer">
          <div className="modal-footer-note">{confirmDisabledReason ?? 'Revise o destino antes de iniciar.'}</div>
          <button className="toolbar-btn secondary" type="button" onClick={onClose}>Cancelar</button>
          <button className="toolbar-btn" type="button" onClick={onConfirm} disabled={!canConfirm}>
            <DownloadIcon /> {enqueue ? 'Enfileirar' : 'Iniciar'}
          </button>
        </div>
      </div>
    </div>
  );
}
