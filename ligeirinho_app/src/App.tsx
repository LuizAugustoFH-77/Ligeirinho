import { useEffect, useMemo, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import './index.css';
import { CancelJobModal } from './components/CancelJobModal';
import { PreviewModal } from './components/PreviewModal';
import { SettingsModal } from './components/SettingsModal';
import { JobCard } from './components/JobCard';
import { JobSection } from './components/JobSection';
import {
  BoltIcon,
  FolderIcon,
  GlobeIcon,
  ListIcon,
  LogoIcon,
  MagnetIcon,
  MaximizeIcon,
  MinimizeIcon,
  PauseIcon,
  PlayIcon,
  QueueIcon,
  RestoreIcon,
  SettingsIcon,
  TrashIcon,
  XIcon,
} from './components/Icons';
import { fmt } from './format';
import { groupJobs } from './selectors';
import { useAppController } from './hooks/useAppController';
import { isTauriRuntime } from './runtime';
import type { Tab } from './types';

const tabLabels: Record<Tab, string> = {
  all: 'Todos',
  http: 'HTTP',
  torrents: 'Torrents',
  completed: 'Concluidos',
};

export default function App() {
  const app = useAppController();
  const [isMaximized, setIsMaximized] = useState(false);
  const [addExpanded, setAddExpanded] = useState(true);
  const desktopWindow = useMemo(() => (isTauriRuntime() ? getCurrentWindow() : null), []);
  const sections = useMemo(() => groupJobs(app.jobs, app.activeTab), [app.jobs, app.activeTab]);

  const activeJobs = useMemo(
    () => app.jobs.filter((job) => job.queue_state === 'running').length,
    [app.jobs],
  );

  const workspaceTitle = useMemo(() => {
    if (app.activeTab === 'completed') return 'Concluidos';
    if (app.activeTab === 'torrents') return 'Torrents';
    if (app.activeTab === 'http') return 'Downloads HTTP';
    return 'Painel geral';
  }, [app.activeTab]);

  const tabCounts = useMemo(() => ({
    all: app.jobs.length,
    http: app.jobs.filter((job) => job.job_type === 'http').length,
    torrents: app.jobs.filter((job) => job.job_type === 'torrent').length,
    completed: app.jobs.filter((job) => job.queue_state === 'completed' || job.state === 'seeding').length,
  }), [app.jobs]);

  useEffect(() => {
    if (!desktopWindow) {
      return;
    }

    let active = true;

    const syncMaximized = async () => {
      try {
        const maximized = await desktopWindow.isMaximized();
        if (active) {
          setIsMaximized(maximized);
        }
      } catch {
        // ignore window state sync issues outside desktop runtime
      }
    };

    void syncMaximized();
    const unlistenPromise = desktopWindow.onResized(() => {
      void syncMaximized();
    });

    return () => {
      active = false;
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [desktopWindow]);

  const handleMinimize = () => {
    if (!desktopWindow) return;
    void desktopWindow.minimize().catch(() => {
      // ignored outside desktop runtime
    });
  };

  const handleToggleMaximize = async () => {
    if (!desktopWindow) return;
    try {
      await desktopWindow.toggleMaximize();
      setIsMaximized(await desktopWindow.isMaximized());
    } catch {
      // ignored outside desktop runtime
    }
  };

  const handleCloseWindow = () => {
    if (!desktopWindow) return;
    void desktopWindow.close().catch(() => {
      // ignored outside desktop runtime
    });
  };

  return (
    <>
      <a className="skip-link" href="#main-content">Pular para o conteudo</a>

      {app.clipboardPrompt && (
        <div className="clipboard-banner" role="status" aria-live="polite" aria-atomic="true">
          <div className="clipboard-banner-copy">
            <strong>Link de download detectado</strong>
            <span>{app.clipboardPrompt}</span>
          </div>
          <div className="clipboard-banner-actions">
            <button className="toolbar-btn secondary" type="button" onClick={app.handleClipboardDismiss}>Ignorar</button>
            <button className="toolbar-btn" type="button" onClick={app.handleClipboardAccept}>Usar agora</button>
          </div>
        </div>
      )}

      {app.preview.source && (
        <PreviewModal
          preview={app.preview.source}
          filename={app.preview.filename}
          outputDir={app.preview.outputDir}
          connections={app.preview.connections}
          enqueue={app.preview.enqueue}
          inspection={app.preview.inspection}
          inspectionPending={app.preview.inspectionPending}
          confirmDisabledReason={app.previewBlockedReason}
          onFilenameChange={(value) => app.setPreview((current) => ({ ...current, filename: value }))}
          onOutputDirChange={(value) => app.setPreview((current) => ({ ...current, outputDir: value }))}
          onConnectionsChange={(value) => app.setPreview((current) => ({ ...current, connections: value }))}
          onEnqueueChange={(value) => app.setPreview((current) => ({ ...current, enqueue: value }))}
          onChooseDir={app.handleChoosePreviewDir}
          onClose={app.closePreview}
          onConfirm={app.handleConfirmPreview}
        />
      )}

      {app.settingsOpen && (
        <SettingsModal
          settings={app.settingsDraft}
          onChange={app.setSettingsDraft}
          onChooseDir={app.handleChooseSettingsDir}
          onSave={app.handleSaveSettings}
          onClose={() => {
            app.setSettingsDraft(app.settings);
            app.setSettingsOpen(false);
          }}
        />
      )}

      {app.cancelDialog.job && (
        <CancelJobModal
          job={app.cancelDialog.job}
          deleteFiles={app.cancelDialog.deleteFiles}
          pending={app.cancelDialog.pending}
          onDeleteFilesChange={(value) => app.setCancelDialog((current) => ({ ...current, deleteFiles: value }))}
          onConfirm={app.handleConfirmCancelJob}
          onClose={app.handleCloseCancelDialog}
        />
      )}

      <div className="toast-container" aria-live="polite" aria-relevant="additions text">
        {app.toasts.map((toast) => (
          <div
            key={toast.id}
            className={`toast toast-${toast.type}`}
            role={toast.type === 'error' ? 'alert' : 'status'}
            aria-atomic="true"
          >
            {toast.text}
          </div>
        ))}
      </div>

      <div className={`app-shell ${isMaximized ? 'maximized' : ''}`}>
        <div className="app-body">
          <aside className="sidebar">
            <div className="titlebar" data-tauri-drag-region onDoubleClick={handleToggleMaximize}>
              <div className="titlebar-main sidebar-title" style={{ pointerEvents: 'none' }}>
                <span className="app-mark"><LogoIcon width="24" height="24" /></span>
                <div className="app-branding">
                  <strong>Ligeirinho</strong>
                  <span>Downloads e Torrents</span>
                </div>
              </div>
            </div>

            <div className="sidebar-nav" aria-label="Filtros de jobs">
              <button className={`nav-item ${app.activeTab === 'all' ? 'active' : ''}`} type="button" aria-pressed={app.activeTab === 'all'} onClick={() => app.setActiveTab('all')}>
                <span><FolderIcon /></span>
                <span>{tabLabels.all}</span>
                <small>{tabCounts.all}</small>
              </button>
              <button className={`nav-item ${app.activeTab === 'http' ? 'active' : ''}`} type="button" aria-pressed={app.activeTab === 'http'} onClick={() => app.setActiveTab('http')}>
                <span><GlobeIcon /></span>
                <span>{tabLabels.http}</span>
                <small>{tabCounts.http}</small>
              </button>
              <button className={`nav-item ${app.activeTab === 'torrents' ? 'active' : ''}`} type="button" aria-pressed={app.activeTab === 'torrents'} onClick={() => app.setActiveTab('torrents')}>
                <span><MagnetIcon /></span>
                <span>{tabLabels.torrents}</span>
                <small>{tabCounts.torrents}</small>
              </button>
              <button className={`nav-item ${app.activeTab === 'completed' ? 'active' : ''}`} type="button" aria-pressed={app.activeTab === 'completed'} onClick={() => app.setActiveTab('completed')}>
                <span><ListIcon /></span>
                <span>{tabLabels.completed}</span>
                <small>{tabCounts.completed}</small>
              </button>
            </div>

            <div className="sidebar-summary">
              <div className="summary-card">
                <span>Ativos</span>
                <strong>{app.summary.activeCount}</strong>
              </div>
              <div className="summary-card">
                <span>Fila</span>
                <strong>{app.summary.queuedCount}</strong>
              </div>
              <div className="summary-card wide">
                <span>Velocidade atual</span>
                <strong>{app.summary.downloadSpeed > 0 ? `${fmt(app.summary.downloadSpeed)}/s` : 'Sem trafego'}</strong>
              </div>
            </div>

            <div className="sidebar-footer">
              <button className="nav-item" type="button" onClick={() => app.setSettingsOpen(true)}>
                <span><SettingsIcon /></span>
                <span>Configuracoes</span>
              </button>
            </div>
          </aside>

          <main className="main-content" id="main-content" tabIndex={-1}>
            <div className="titlebar titlebar-main-window">
              <div className="titlebar-main titlebar-spacer" data-tauri-drag-region onDoubleClick={handleToggleMaximize}>
                <div className="workspace-copy">
                  <strong>{workspaceTitle}</strong>
                  <span>{activeJobs > 0 ? `${activeJobs} job(s) em andamento` : 'Nenhum job em andamento agora'}</span>
                </div>
              </div>
              <div className="titlebar-controls">
                <button className="window-control" type="button" aria-label="Minimizar janela" onClick={handleMinimize}><MinimizeIcon /></button>
                <button className="window-control" type="button" aria-label={isMaximized ? 'Restaurar janela' : 'Maximizar janela'} onClick={handleToggleMaximize}>{isMaximized ? <RestoreIcon /> : <MaximizeIcon />}</button>
                <button className="window-control close" type="button" aria-label="Fechar janela" onClick={handleCloseWindow}><XIcon /></button>
              </div>
            </div>

            <div className="winui-toolbar">
              <button
                className="winui-toolbar-btn primary"
                type="button"
                aria-expanded={addExpanded}
                aria-controls="add-download-panel"
                onClick={() => setAddExpanded((current) => !current)}
              >
                <BoltIcon width="16" height="16" />
                {addExpanded ? 'Ocultar entrada' : 'Adicionar URL'}
              </button>
              <button className="winui-toolbar-btn" type="button" onClick={app.handleSelectTorrentFile}>
                <FolderIcon />
                Abrir .torrent
              </button>
              <button className="winui-toolbar-btn" type="button" onClick={app.handlePauseAllJobs}>
                <PauseIcon />
                Pausar tudo
              </button>
              <button className="winui-toolbar-btn" type="button" onClick={app.handleResumeAllJobs}>
                <PlayIcon />
                Retomar tudo
              </button>
              <button className="winui-toolbar-btn" type="button" onClick={app.handleProcessQueue}>
                <QueueIcon />
                Processar fila
              </button>
              <button className="winui-toolbar-btn subtle-danger" type="button" onClick={app.handleClearCompleted}>
                <TrashIcon />
                Limpar concluidos
              </button>
            </div>

            <section className="download-list">
              {addExpanded && (
                <div className="add-card" id="add-download-panel">
                  <div className="add-card-header-row">
                    <div className="add-card-header">
                      <strong>Novo download</strong>
                      <span>Cole um link HTTP/HTTPS ou um magnet e confirme o destino antes de iniciar.</span>
                    </div>
                    <button className="collapse-btn" type="button" onClick={() => setAddExpanded(false)}>Fechar</button>
                  </div>
                  <div className="add-card-body">
                    <label className="sr-only" htmlFor="download-source-input">Link ou magnet do download</label>
                    <input
                      id="download-source-input"
                      name="download-source"
                      className="winui-input"
                      type="url"
                      inputMode="url"
                      autoComplete="off"
                      autoCapitalize="none"
                      placeholder="Cole um link de download ou magnet (https://… ou magnet:?…)"
                      value={app.urlInput}
                      onChange={(event) => app.setUrlInput(event.target.value)}
                      onKeyDown={(event) => event.key === 'Enter' && void app.handleSubmitSource()}
                      disabled={app.scanning}
                      spellCheck={false}
                    />
                    <button className="winui-primary-btn" type="button" onClick={app.handleSubmitSource} disabled={app.scanning || !app.urlInput.trim()}>
                      {app.scanning ? 'Escaneando…' : 'Analisar'}
                    </button>
                    <button className="winui-secondary-btn" type="button" onClick={app.handleSelectTorrentFile} title="Procurar arquivo no computador">
                      <FolderIcon />
                      Procurar .torrent
                    </button>
                  </div>
                </div>
              )}

              {sections.length > 0 ? (
                sections.map((section) => (
                  <JobSection key={section.key} title={section.title} count={section.jobs.length} tone={section.tone}>
                    {section.jobs.map((job) => (
                      <JobCard
                        key={job.id}
                        job={job}
                        speed={app.getDisplaySpeed(job)}
                        etaSeconds={app.getEtaSeconds(job)}
                        onPause={app.handlePauseJob}
                        onResume={app.handleResumeJob}
                        onCancel={app.handleRequestCancelJob}
                        onOpenFolder={app.handleOpenFolder}
                        onOpenFile={app.handleOpenFile}
                        onRemove={app.handleRemoveJob}
                      />
                    ))}
                  </JobSection>
                ))
              ) : (
                <div className="empty-state">
                  <BoltIcon width="48" height="48" />
                  <h2>Nada por aqui ainda</h2>
                  <p>
                    {app.activeTab === 'completed'
                      ? 'Quando algum job terminar, ele aparece aqui para voce limpar ou revisar.'
                      : 'Adicione um link ou abra um arquivo .torrent para comecar um novo download.'}
                  </p>
                </div>
              )}
            </section>
          </main>
        </div>
      </div>
    </>
  );
}
