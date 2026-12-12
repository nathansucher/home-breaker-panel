const THEME_STORAGE_KEY = 'hbp-theme';

/**
 * Resolve the initial dark mode preference from localStorage or the OS media query.
 */
export function getInitialDarkMode(): boolean {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === 'dark') return true;
    if (saved === 'light') return false;
  } catch {
    // Storage access can throw in restricted or private browsing contexts.
  }

  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
  }

  return true;
}

/**
 * Synchronously apply the initial theme class to the root element before React mounts.
 */
export function initTheme(): boolean {
  const darkMode = getInitialDarkMode();
  if (typeof document !== 'undefined') {
    document.documentElement.classList.toggle('dark', darkMode);
  }
  return darkMode;
}

/**
 * Persist the user's explicit theme selection to localStorage.
 */
export function saveTheme(darkMode: boolean): void {
  try {
    localStorage.setItem(THEME_STORAGE_KEY, darkMode ? 'dark' : 'light');
  } catch {
    // Ignore storage write failures when persistence is unavailable.
  }
}
