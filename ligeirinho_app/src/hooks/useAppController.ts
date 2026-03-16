import { useEffect, useRef, useState } from 'react';
import {
  cancelDownload,
  cancelTorrent,
  clearCompletedJobs,
  inspectDestination,
  listJobs,
  openJobFile,
  openJobFolder,
  pauseDownload,
  pauseTorrent,
  processQueue,
  removeJobEntry,
  retryJob,
  resumeDownload,
  resumeTorrent,
  saveSettings,
  scanSource,
  startDownload,
  startTorrent,
} from '../ipc';
import { isTauriRuntime } from '../runtime';
import { isDownloadableUrl, summarizeJobs } from '../selectors';
import type { AppSettings, CancelDialogState, DestinationInspection, PersistedJob, SourcePreview, Tab, ToastMessage } from '../types';

const DEFAULT_SETTINGS: AppSettings = {
  default_download_dir: '',
  default_connections: 8,
  max_concurrent_jobs: 2,
  queue_new_jobs_by_default: false,
  open_on_complete: false,
  keep_seeding: true,
  auto_clear_finished: false,
  clipboard_monitoring: true,
  theme: 'system',
};

interface PreviewState {
  source: SourcePreview | null;
  filename: string;
  outputDir: string;
  connections: number;
  enqueue: boolean;
  inspection: DestinationInspection | null;
  inspectionPending: boolean;
}

const EMPTY_PREVIEW: PreviewState = {
  source: null,
  filename: '',
  outputDir: '',
  connections: 8,
  enqueue: false,
  inspection: null,
  inspectionPending: false,
};

const EMPTY_CANCEL_DIALOG: CancelDialogState = {
  job: null,
  deleteFiles: false,
  pending: false,
};

let toastIdCounter = 0;

function resolvePreviewFilename(source: SourcePreview | null, filename: string) {
  if (!source) return '';
  return source.source_type === 'torrent' ? source.name.trim() : filename.trim();
}

function previewBlockReason(
  source: SourcePreview | null,
  outputDir: string,
  filename: string,
  inspection: DestinationInspection | null,
  inspectionPending: boolean,
) {
  if (!source) return 'Nenhuma fonte pronta para iniciar.';
  if (!outputDir.trim()) return 'Escolha uma pasta de destino.';

  const resolvedFilename = resolvePreviewFilename(source, filename);
  if (source.source_type === 'http' && !resolvedFilename) {
    return 'Informe um nome de arquivo valido.';
  }

  if (inspectionPending) return 'Aguarde a verificacao do destino.';
  if (!inspection) return 'Nao foi possivel verificar o destino.';
  if (inspection.duplicate_source) return 'Essa fonte ja esta em outro job ativo.';
  if (inspection.duplicate_destination) return 'Ja existe outro job ativo usando esse destino.';
  if (inspection.file_exists) return 'Ja existe arquivo ou pasta no destino informado.';

  return null;
}

export function useAppController() {
  const [urlInput, setUrlInput] = useState('');
  const [activeTab, setActiveTab] = useState<Tab>('all');
  const [jobs, setJobs] = useState<Record<string, PersistedJob>>({});
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [settingsDraft, setSettingsDraft] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [clipboardPrompt, setClipboardPrompt] = useState<string | null>(null);
  const [preview, setPreview] = useState<PreviewState>(EMPTY_PREVIEW);
  const [cancelDialog, setCancelDialog] = useState<CancelDialogState>(EMPTY_CANCEL_DIALOG);
  const [scanning, setScanning] = useState(false);
  const lastClipboardRef = useRef('');
  const dismissedClipboardRef = useRef('');
  const speedSamplesRef = useRef<Record<string, Array<{ at: number; bytes: number }>>>({});

  const addToast = (text: string, type: ToastMessage['type'] = 'info') => {
    const id = ++toastIdCounter;
    setToasts(current => [...current, { id, text, type }]);
    window.setTimeout(() => {
      setToasts(current => current.filter(toast => toast.id !== id));
    }, 4000);
  };

  const replaceJobs = (nextJobs: PersistedJob[]) => {
    const mapped: Record<string, PersistedJob> = {};
    nextJobs.forEach(job => {
      mapped[job.id] = job;
      if (job.job_type === 'http') {
        const samples = speedSamplesRef.current[job.id] ?? [];
        speedSamplesRef.current[job.id] = [...samples, { at: Date.now(), bytes: job.downloaded_bytes }].filter(sample => Date.now() - sample.at <= 7000);
      }
    });
    setJobs(mapped);
  };

  const upsertJob = (job: PersistedJob) => {
    if (job.job_type === 'http') {
      const samples = speedSamplesRef.current[job.id] ?? [];
      speedSamplesRef.current[job.id] = [...samples, { at: Date.now(), bytes: job.downloaded_bytes }].filter(sample => Date.now() - sample.at <= 7000);
    }
    setJobs(current => ({ ...current, [job.id]: job }));
  };

  const applyTheme = (theme: AppSettings['theme']) => {
    let active = theme;
    if (theme === 'system') {
      active = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    }
    document.documentElement.dataset.theme = active;
  };

  useEffect(() => {
    applyTheme(settings.theme || 'system');
    const mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
    const handler = () => {
      if (settings.theme === 'system') {
        applyTheme('system');
      }
    };
    mediaQuery.addEventListener('change', handler);
    return () => mediaQuery.removeEventListener('change', handler);
  }, [settings.theme]);

  const refreshSnapshot = async () => {
    const snapshot = await listJobs();
    replaceJobs(snapshot.jobs);
    setSettings(snapshot.settings);
    setSettingsDraft(snapshot.settings);
    setPreview(current => ({
      ...current,
      outputDir: current.source ? current.outputDir || snapshot.settings.default_download_dir : snapshot.settings.default_download_dir,
      connections: current.source ? current.connections || snapshot.settings.default_connections : snapshot.settings.default_connections,
      enqueue: current.source ? current.enqueue : snapshot.settings.queue_new_jobs_by_default,
    }));
  };

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const bootstrap = async () => {
      try {
        const snapshot = await listJobs();
        replaceJobs(snapshot.jobs);
        setSettings(snapshot.settings);
        setSettingsDraft(snapshot.settings);
        setPreview(current => ({
          ...current,
          outputDir: current.source ? current.outputDir || snapshot.settings.default_download_dir : snapshot.settings.default_download_dir,
          connections: current.source ? current.connections || snapshot.settings.default_connections : snapshot.settings.default_connections,
          enqueue: current.source ? current.enqueue : snapshot.settings.queue_new_jobs_by_default,
        }));
        await processQueue();
      } catch (error) {
        addToast(`Falha carregando jobs: ${error}`, 'error');
      }
    };

    bootstrap();

    let disposed = false;
    const unsubs: Array<() => void> = [];
    const registerListeners = async () => {
      const { listen } = await import('@tauri-apps/api/event');
      const jobUpdatedUnsub = await listen<PersistedJob>('job-updated', ({ payload }) => {
        upsertJob(payload);
      });
      if (disposed) {
        jobUpdatedUnsub();
      } else {
        unsubs.push(jobUpdatedUnsub);
      }

      const jobRemovedUnsub = await listen<string>('job-removed', ({ payload }) => {
        setJobs(current => {
          const next = { ...current };
          delete next[payload];
          return next;
        });
        delete speedSamplesRef.current[payload];
      });
      if (disposed) {
        jobRemovedUnsub();
      } else {
        unsubs.push(jobRemovedUnsub);
      }
    };

    void registerListeners();

    return () => {
      disposed = true;
      unsubs.forEach(unsub => unsub());
    };
  }, []);

  useEffect(() => {
    if (!isTauriRuntime() || !settings.clipboard_monitoring) return;
    const interval = window.setInterval(async () => {
      try {
        const { readText } = await import('@tauri-apps/plugin-clipboard-manager');
        const text = await readText();
        const next = text?.trim();
        if (!next || next === lastClipboardRef.current || next === dismissedClipboardRef.current) return;
        if (isDownloadableUrl(next) || next.startsWith('magnet:')) {
          lastClipboardRef.current = next;
          setClipboardPrompt(next);
        }
      } catch {
        // clipboard access can fail on startup or when the OS blocks reads
      }
    }, 2000);

    return () => window.clearInterval(interval);
  }, [settings.clipboard_monitoring]);

  useEffect(() => {
    const currentPreview = preview.source;
    if (!currentPreview) {
      return;
    }

    const filename = resolvePreviewFilename(currentPreview, preview.filename) || currentPreview.name;
    if (!preview.outputDir.trim() || !filename) {
      setPreview(current => ({ ...current, inspection: null, inspectionPending: false }));
      return;
    }

    let active = true;
    const timeoutId = window.setTimeout(() => {
      setPreview(current => ({ ...current, inspectionPending: true }));
      inspectDestination(currentPreview.source, preview.outputDir, filename)
        .then(result => {
          if (!active) return;
          setPreview(current => ({ ...current, inspection: result, inspectionPending: false }));
        })
        .catch(() => {
          if (!active) return;
          setPreview(current => ({ ...current, inspection: null, inspectionPending: false }));
        });
    }, 180);

    return () => {
      active = false;
      window.clearTimeout(timeoutId);
    };
  }, [preview.source, preview.filename, preview.outputDir]);

  const getHttpSpeed = (job: PersistedJob) => {
    if (job.job_type !== 'http') return job.download_speed;
    const samples = speedSamplesRef.current[job.id] ?? [];
    if (samples.length < 2) return 0;
    const recent = samples.filter(sample => Date.now() - sample.at <= 5000);
    if (recent.length < 2) return 0;
    const first = recent[0];
    const last = recent[recent.length - 1];
    const elapsed = (last.at - first.at) / 1000;
    if (elapsed <= 0) return 0;
    return Math.max(0, (last.bytes - first.bytes) / elapsed);
  };

  const getDisplaySpeed = (job: PersistedJob) => (job.job_type === 'torrent' ? job.download_speed : getHttpSpeed(job));

  const getEtaSeconds = (job: PersistedJob) => {
    if (job.eta_seconds) return job.eta_seconds;
    const speed = getDisplaySpeed(job);
    const remaining = Math.max(0, job.total_bytes - job.downloaded_bytes);
    if (!speed || !remaining) return null;
    return Math.ceil(remaining / speed);
  };

  const chooseDirectory = async (defaultPath: string) => {
    if (!isTauriRuntime()) {
      addToast('Selecao de pasta so funciona no app desktop', 'info');
      return null;
    }
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({ directory: true, multiple: false, defaultPath });
    return typeof selected === 'string' ? selected : null;
  };

  const scanAndPreview = async (source: string) => {
    if (!isTauriRuntime()) {
      addToast('Escanear fontes exige o runtime Tauri do app desktop', 'error');
      return false;
    }
    setScanning(true);
    try {
      const result = await scanSource(source);
      setPreview({
        source: result,
        filename: result.name,
        outputDir: settings.default_download_dir,
        connections: settings.default_connections,
        enqueue: settings.queue_new_jobs_by_default,
        inspection: null,
        inspectionPending: true,
      });
      return true;
    } catch (error) {
      addToast(`Scan falhou: ${error}`, 'error');
      return false;
    } finally {
      setScanning(false);
    }
  };

  const handleSubmitSource = async () => {
    const input = urlInput.trim();
    if (!input || scanning) return;
    const scanned = await scanAndPreview(input);
    if (scanned) {
      setUrlInput('');
    }
  };

  const handleSelectTorrentFile = async () => {
    if (!isTauriRuntime()) {
      addToast('Selecao de torrent so funciona no app desktop', 'info');
      return;
    }
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({
      multiple: false,
      filters: [{ name: 'Torrent', extensions: ['torrent'] }],
    });
    if (typeof selected === 'string') {
      const scanned = await scanAndPreview(selected);
      if (scanned) {
        setUrlInput('');
      }
    }
  };

  const handleChoosePreviewDir = async () => {
    const selected = await chooseDirectory(preview.outputDir || settings.default_download_dir);
    if (selected) {
      setPreview(current => ({ ...current, outputDir: selected }));
    }
  };

  const handleChooseSettingsDir = async () => {
    const selected = await chooseDirectory(settingsDraft.default_download_dir || settings.default_download_dir);
    if (selected) {
      setSettingsDraft(current => ({ ...current, default_download_dir: selected }));
    }
  };

  const closePreview = () => setPreview(EMPTY_PREVIEW);

  const pauseJobInternal = async (job: PersistedJob) => {
    if (job.job_type === 'http') {
      await pauseDownload(job.id);
      return;
    }

    await pauseTorrent(job.id);
  };

  const resumeJobInternal = async (job: PersistedJob) => {
    let nextJob: PersistedJob;
    if (job.queue_state === 'failed' || job.queue_state === 'canceled') {
      nextJob = await retryJob(job.id);
    } else if (job.job_type === 'http') {
      nextJob = await resumeDownload(job.id);
    } else {
      nextJob = await resumeTorrent(job.id);
    }

    upsertJob(nextJob);
    return nextJob;
  };

  const handleConfirmPreview = async () => {
    if (!preview.source) return;
    if (!isTauriRuntime()) {
      addToast('Iniciar downloads exige o runtime Tauri do app desktop', 'error');
      return;
    }

    const outputDir = preview.outputDir.trim();
    const filename = resolvePreviewFilename(preview.source, preview.filename);

    if (!outputDir) {
      addToast('Escolha uma pasta de destino antes de iniciar', 'error');
      return;
    }

    if (preview.source.source_type === 'http' && !filename) {
      addToast('Informe um nome de arquivo valido antes de iniciar', 'error');
      return;
    }

    try {
      setPreview(current => ({ ...current, inspectionPending: true }));
      const nextInspection = await inspectDestination(preview.source.source, outputDir, filename || preview.source.name);
      setPreview(current => ({ ...current, inspection: nextInspection, inspectionPending: false }));

      const blockedReason = previewBlockReason(
        preview.source,
        outputDir,
        preview.filename,
        nextInspection,
        false,
      );

      if (blockedReason) {
        addToast(blockedReason, 'error');
        return;
      }

      if (preview.source.source_type === 'torrent') {
        upsertJob(await startTorrent({
          source: preview.source.source,
          outputDir,
          enqueue: preview.enqueue,
        }));
      } else {
        upsertJob(await startDownload({
          url: preview.source.source,
          connections: Math.max(1, preview.connections || settings.default_connections),
          outputDir,
          filenameOverride: filename || null,
          enqueue: preview.enqueue,
        }));
      }

      closePreview();
      addToast(preview.enqueue ? 'Job enfileirado' : 'Job iniciado', 'success');
    } catch (error) {
      setPreview(current => ({ ...current, inspectionPending: false }));
      addToast(`Falha iniciando job: ${error}`, 'error');
    }
  };

  const handlePauseJob = async (job: PersistedJob) => {
    if (!isTauriRuntime()) {
      addToast('Controles de download so funcionam no app desktop', 'info');
      return;
    }
    try {
      await pauseJobInternal(job);
    } catch (error) {
      addToast(`Falha pausando job: ${error}`, 'error');
    }
  };

  const handleOpenFolder = async (job: PersistedJob) => {
    if (!isTauriRuntime()) {
      addToast('Recurso so funciona no app desktop', 'info');
      return;
    }
    try {
      await openJobFolder(job.id);
    } catch (error) {
      addToast(`Falha abrindo pasta: ${error}`, 'error');
    }
  };

  const handleOpenFile = async (job: PersistedJob) => {
    if (!isTauriRuntime()) {
      addToast('Recurso so funciona no app desktop', 'info');
      return;
    }
    try {
      await openJobFile(job.id);
    } catch (error) {
      addToast(`Falha abrindo arquivo: ${error}`, 'error');
    }
  };

  const handleRemoveJob = async (job: PersistedJob) => {
    if (!isTauriRuntime()) {
      addToast('Recurso so funciona no app desktop', 'info');
      return;
    }
    try {
      await removeJobEntry(job.id);
      addToast('Job removido da lista', 'info');
    } catch (error) {
      addToast(`Falha removendo job: ${error}`, 'error');
    }
  };

  const handleRequestCancelJob = (job: PersistedJob) => {
    setCancelDialog({
      job,
      deleteFiles: false,
      pending: false,
    });
  };

  const handleCloseCancelDialog = () => {
    setCancelDialog((current) => (current.pending ? current : EMPTY_CANCEL_DIALOG));
  };

  const handleConfirmCancelJob = async () => {
    const job = cancelDialog.job;
    if (!job) return;
    if (!isTauriRuntime()) {
      addToast('Controles de download so funcionam no app desktop', 'info');
      return;
    }

    setCancelDialog((current) => ({ ...current, pending: true }));

    try {
      if (job.job_type === 'http') {
        await cancelDownload(job.id, cancelDialog.deleteFiles);
      } else {
        await cancelTorrent(job.id, cancelDialog.deleteFiles);
      }
      setCancelDialog(EMPTY_CANCEL_DIALOG);
      addToast(cancelDialog.deleteFiles ? 'Job cancelado e arquivos removidos' : 'Job cancelado', 'info');
    } catch (error) {
      setCancelDialog((current) => ({ ...current, pending: false }));
      addToast(`Falha cancelando job: ${error}`, 'error');
    }
  };

  const handleResumeJob = async (job: PersistedJob) => {
    if (!isTauriRuntime()) {
      addToast('Controles de download so funcionam no app desktop', 'info');
      return;
    }
    try {
      await resumeJobInternal(job);
    } catch (error) {
      addToast(`Falha retomando job: ${error}`, 'error');
    }
  };

  const handlePauseAllJobs = async () => {
    if (!isTauriRuntime()) {
      addToast('Controles de download so funcionam no app desktop', 'info');
      return;
    }

    let paused = 0;
    for (let attempt = 0; attempt < 6; attempt += 1) {
      const snapshot = await listJobs();
      replaceJobs(snapshot.jobs);
      const pausableJobs = snapshot.jobs.filter(
        (job) => job.queue_state === 'running' && ['downloading', 'connecting', 'seeding'].includes(job.state),
      );

      if (pausableJobs.length === 0) {
        break;
      }

      for (const job of pausableJobs) {
        try {
          await pauseJobInternal(job);
          paused += 1;
        } catch {
          // individual failures keep the bulk action going
        }
      }
    }

    addToast(paused > 0 ? `${paused} job(s) pausado(s)` : 'Nenhum job ativo para pausar', 'info');
  };

  const handleResumeAllJobs = async () => {
    if (!isTauriRuntime()) {
      addToast('Controles de download so funcionam no app desktop', 'info');
      return;
    }

    const resumableJobs = Object.values(jobs).filter(
      (job) => job.queue_state === 'queued' || job.queue_state === 'paused' || job.queue_state === 'failed' || job.queue_state === 'canceled',
    );

    if (resumableJobs.length === 0) {
      addToast('Nenhum job parado ou enfileirado para retomar', 'info');
      return;
    }

    let resumed = 0;
    for (const job of resumableJobs) {
      try {
        await resumeJobInternal(job);
        resumed += 1;
      } catch {
        // individual failures keep the bulk action going
      }
    }

    addToast(resumed > 0 ? `${resumed} job(s) retomado(s)` : 'Nenhum job foi retomado', 'info');
  };

  const handleSaveSettings = async () => {
    if (!isTauriRuntime()) {
      addToast('Preferencias persistidas so funcionam no app desktop', 'info');
      return;
    }
    try {
      const next = await saveSettings({
        ...settingsDraft,
        default_connections: Math.max(1, settingsDraft.default_connections || 1),
        max_concurrent_jobs: Math.max(1, settingsDraft.max_concurrent_jobs || 1),
      });
      setSettings(next);
      setSettingsDraft(next);
      setSettingsOpen(false);
      setPreview(current =>
        current.source
          ? current
          : {
              ...current,
              outputDir: next.default_download_dir,
              connections: next.default_connections,
              enqueue: next.queue_new_jobs_by_default,
            },
      );
      await processQueue();
      addToast('Preferencias salvas', 'success');
    } catch (error) {
      addToast(`Falha salvando preferencias: ${error}`, 'error');
    }
  };

  const handleClearCompleted = async () => {
    if (!isTauriRuntime()) {
      addToast('Limpeza de jobs so funciona no app desktop', 'info');
      return;
    }
    try {
      const removed = await clearCompletedJobs();
      if (removed > 0) {
        await refreshSnapshot();
      }
      addToast(removed > 0 ? `${removed} job(s) limpo(s)` : 'Nenhum job concluido para limpar', 'info');
    } catch (error) {
      addToast(`Falha limpando concluidos: ${error}`, 'error');
    }
  };

  const handleProcessQueue = async () => {
    if (!isTauriRuntime()) {
      addToast('Fila de jobs so funciona no app desktop', 'info');
      return;
    }
    try {
      const started = await processQueue();
      addToast(started > 0 ? `${started} job(s) tirado(s) da fila` : 'Fila ja esta no limite ou vazia', 'info');
    } catch (error) {
      addToast(`Falha processando fila: ${error}`, 'error');
    }
  };

  const handleClipboardAccept = async () => {
    if (!clipboardPrompt) return;
    const next = clipboardPrompt;
    setClipboardPrompt(null);
    await scanAndPreview(next);
  };

  const handleClipboardDismiss = () => {
    if (clipboardPrompt) dismissedClipboardRef.current = clipboardPrompt;
    setClipboardPrompt(null);
  };

  const allJobs = Object.values(jobs);
  const summary = summarizeJobs(allJobs, getDisplaySpeed);
  const previewBlockedReason = previewBlockReason(
    preview.source,
    preview.outputDir,
    preview.filename,
    preview.inspection,
    preview.inspectionPending,
  );

  return {
    urlInput,
    setUrlInput,
    activeTab,
    setActiveTab,
    jobs: allJobs,
    settings,
    settingsDraft,
    setSettingsDraft,
    settingsOpen,
    setSettingsOpen,
    toasts,
    clipboardPrompt,
    preview,
    cancelDialog,
    scanning,
    summary,
    previewBlockedReason,
    getDisplaySpeed,
    getEtaSeconds,
    handleSubmitSource,
    handleSelectTorrentFile,
    handleChoosePreviewDir,
    handleChooseSettingsDir,
    handleConfirmPreview,
    handlePauseJob,
    handleOpenFolder,
    handleOpenFile,
    handleRemoveJob,
    handlePauseAllJobs,
    handleResumeJob,
    handleResumeAllJobs,
    handleRequestCancelJob,
    handleCloseCancelDialog,
    handleConfirmCancelJob,
    handleSaveSettings,
    handleClearCompleted,
    handleProcessQueue,
    handleClipboardAccept,
    handleClipboardDismiss,
    closePreview,
    setCancelDialog,
    setPreview,
  };
}
