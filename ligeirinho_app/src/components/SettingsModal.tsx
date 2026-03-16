import type { AppSettings } from '../types';
import { FolderIcon, SettingsIcon, XIcon } from './Icons';
import { useDialogA11y } from '../hooks/useDialogA11y';

interface SettingsModalProps {
  settings: AppSettings;
  onChange: (settings: AppSettings) => void;
  onChooseDir: () => void;
  onSave: () => void;
  onClose: () => void;
}

export function SettingsModal({ settings, onChange, onChooseDir, onSave, onClose }: SettingsModalProps) {
  const update = <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => {
    onChange({ ...settings, [key]: value });
  };
  const { titleId } = useDialogA11y({ open: true, onClose });

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal-content settings-modal" role="dialog" aria-modal="true" aria-labelledby={titleId} onClick={event => event.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title-row">
            <span className="modal-icon"><SettingsIcon /></span>
            <div>
              <h2 id={titleId}>Preferencias</h2>
              <span className="modal-subtitle">Fila, clipboard, pasta padrao e comportamento ao concluir</span>
            </div>
          </div>
          <button className="modal-close" type="button" aria-label="Fechar preferencias" onClick={onClose}><XIcon /></button>
        </div>

        <div className="modal-body settings-grid">
          <label className="modal-field">
            <span>Tema</span>
            <select
              name="theme"
              value={settings.theme || 'system'}
              onChange={event => update('theme', event.target.value as AppSettings['theme'])}
            >
              <option value="system">Sistema</option>
              <option value="light">Claro</option>
              <option value="dark">Escuro</option>
            </select>
          </label>

          <label className="modal-field">
              <span>Pasta padrao</span>
              <div className="field-inline">
                <input name="defaultDownloadDir" autoComplete="off" value={settings.default_download_dir} onChange={event => update('default_download_dir', event.target.value)} spellCheck={false} />
                <button className="toolbar-btn secondary icon-only" onClick={onChooseDir} type="button" aria-label="Selecionar pasta padrao">
                  <FolderIcon />
                </button>
            </div>
          </label>

          <label className="modal-field">
            <span>Conexoes HTTP padrao</span>
            <input
              type="number"
              name="defaultConnections"
              min={1}
              max={32}
              value={settings.default_connections}
              onChange={event => update('default_connections', Number(event.target.value))}
            />
          </label>

          <label className="modal-field">
            <span>Jobs simultaneos</span>
            <input
              type="number"
              name="maxConcurrentJobs"
              min={1}
              max={12}
              value={settings.max_concurrent_jobs}
              onChange={event => update('max_concurrent_jobs', Number(event.target.value))}
            />
          </label>

          <label className="toggle-field">
            <input
              type="checkbox"
              checked={settings.queue_new_jobs_by_default}
              onChange={event => update('queue_new_jobs_by_default', event.target.checked)}
            />
            <span className="toggle-copy">Enfileirar novos jobs por padrao</span>
          </label>

          <label className="toggle-field">
            <input
              type="checkbox"
              checked={settings.open_on_complete}
              onChange={event => update('open_on_complete', event.target.checked)}
            />
            <span className="toggle-copy">Abrir pasta ou arquivo ao concluir</span>
          </label>

          <label className="toggle-field">
            <input
              type="checkbox"
              checked={settings.keep_seeding}
              onChange={event => update('keep_seeding', event.target.checked)}
            />
            <span className="toggle-copy">Continuar semeando torrents concluidos</span>
          </label>

          <label className="toggle-field">
            <input
              type="checkbox"
              checked={settings.auto_clear_finished}
              onChange={event => update('auto_clear_finished', event.target.checked)}
            />
            <span className="toggle-copy">Limpar jobs concluidos automaticamente</span>
          </label>

          <label className="toggle-field">
            <input
              type="checkbox"
              checked={settings.clipboard_monitoring}
              onChange={event => update('clipboard_monitoring', event.target.checked)}
            />
            <span className="toggle-copy">Monitorar clipboard para links de download</span>
          </label>
        </div>

        <div className="modal-footer">
          <div className="modal-footer-note">A pasta padrao nao pode ficar vazia.</div>
          <button className="toolbar-btn secondary" type="button" onClick={onClose}>Fechar</button>
          <button className="toolbar-btn" type="button" onClick={onSave} disabled={!settings.default_download_dir.trim()}>Salvar</button>
        </div>
      </div>
    </div>
  );
}
