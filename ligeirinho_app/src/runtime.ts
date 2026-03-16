export function isTauriRuntime() {
  if (typeof window === 'undefined') {
    return false;
  }

  const tauriWindow = window as Window & {
    __TAURI__?: unknown;
    __TAURI_INTERNALS__?: unknown;
  };

  return Boolean(
    tauriWindow.__TAURI_INTERNALS__ ||
    tauriWindow.__TAURI__ ||
    (typeof navigator !== 'undefined' && navigator.userAgent.includes('Tauri')),
  );
}
