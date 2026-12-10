import { useEffect, useState } from 'react';
import {
  ArrowLeftRight,
  Cpu,
  KeyRound,
  Layers,
  LogOut,
  Moon,
  Search,
  Sun,
  Wrench,
  Zap,
} from 'lucide-react';
import { getHealth, HealthStatus, logout } from '../../api/auth';
import { ChangePasswordModal } from '../auth/ChangePasswordModal';

type TabKey = 'panels' | 'floors' | 'upgrades' | 'search';

interface AppShellProps {
  username: string;
  onLoggedOut: () => void;
}

export function AppShell({ username, onLoggedOut }: AppShellProps) {
  const [activeTab, setActiveTab] = useState<TabKey>('panels');
  const [darkMode, setDarkMode] = useState(true);
  const [showPasswordModal, setShowPasswordModal] = useState(false);
  const [health, setHealth] = useState<HealthStatus | null>(null);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', darkMode);
  }, [darkMode]);

  useEffect(() => {
    getHealth()
      .then(setHealth)
      .catch(() => setHealth(null));
  }, []);

  async function handleLogout() {
    try {
      await logout();
    } finally {
      onLoggedOut();
    }
  }

  const navItems: { key: TabKey; label: string; icon: typeof Cpu }[] = [
    { key: 'panels', label: 'Panels', icon: Cpu },
    { key: 'floors', label: 'Floors', icon: Layers },
    { key: 'upgrades', label: 'Upgrades', icon: ArrowLeftRight },
    { key: 'search', label: 'Search', icon: Search },
  ];

  return (
    <div className="min-h-screen bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100 pb-20 md:pb-0">
      <header className="sticky top-0 z-30 border-b border-slate-200 bg-white/90 backdrop-blur-md dark:border-slate-800 dark:bg-slate-900/90">
        <div className="mx-auto flex h-14 max-w-7xl items-center justify-between px-4">
          <div className="flex items-center gap-3">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-amber-500/15 text-amber-500 ring-1 ring-amber-500/30">
              <Zap className="h-4 w-4" />
            </div>
            <div className="flex items-baseline gap-2">
              <span className="font-semibold tracking-tight">Home Breaker Panel</span>
              {health && (
                <span className="hidden sm:inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2 py-0.5 text-[11px] font-medium text-emerald-600 dark:text-emerald-400">
                  <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
                  v{health.version}
                </span>
              )}
            </div>
          </div>

          <nav className="hidden md:flex items-center gap-1">
            {navItems.map((item) => {
              const Icon = item.icon;
              const active = activeTab === item.key;
              return (
                <button
                  key={item.key}
                  type="button"
                  onClick={() => setActiveTab(item.key)}
                  className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                    active
                      ? 'bg-amber-500/15 text-amber-600 dark:text-amber-400'
                      : 'text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800'
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" />
                  {item.label}
                </button>
              );
            })}
          </nav>

          <div className="flex items-center gap-2">
            <span className="hidden sm:inline text-xs text-slate-500 dark:text-slate-400">
              {username}
            </span>
            <button
              type="button"
              onClick={() => setDarkMode((d) => !d)}
              className="rounded-lg border border-slate-200 p-1.5 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
              title="Toggle theme"
              aria-label="Toggle theme"
            >
              {darkMode ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            </button>
            <button
              type="button"
              onClick={() => setShowPasswordModal(true)}
              className="rounded-lg border border-slate-200 p-1.5 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
              title="Change password"
              aria-label="Change password"
            >
              <KeyRound className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={handleLogout}
              className="flex items-center gap-1.5 rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              <LogOut className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">Sign Out</span>
            </button>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-7xl px-4 py-8">
        <div className="mb-6 rounded-2xl border border-slate-200 bg-white p-6 shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center gap-3 mb-2">
            <Wrench className="h-5 w-5 text-amber-500" />
            <h1 className="text-lg font-semibold">Phase 1 Foundation Ready</h1>
          </div>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Authenticated as <span className="font-medium text-slate-900 dark:text-slate-200">{username}</span>.
            SQLite schema (12 tables), Argon2id single-user auth, CSRF protection, and Docker healthcheck pipeline are active.
          </p>
        </div>

        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <div className="rounded-xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
            <div className="text-xs font-semibold uppercase tracking-wider text-amber-500 mb-1">
              Phase 2
            </div>
            <h2 className="font-medium mb-1">Breaker Panels & Pushmatic</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Visual panels (toggle &amp; Bulldog split-bus Pushmatic), L1/L2 validation, SPD &amp; panel accessories.
            </p>
          </div>
          <div className="rounded-xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
            <div className="text-xs font-semibold uppercase tracking-wider text-amber-500 mb-1">
              Phase 3
            </div>
            <h2 className="font-medium mb-1">Floor Plans &amp; Fixtures</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              SVG room builder, optional image underlay, typed pins, and downstream GFCI chains.
            </p>
          </div>
          <div className="rounded-xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
            <div className="text-xs font-semibold uppercase tracking-wider text-amber-500 mb-1">
              Phase 4
            </div>
            <h2 className="font-medium mb-1">Trace, Print &amp; Backup</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Bidirectional split-view tracing, Cmd/Ctrl+K search, printable directory, and .zip backups.
            </p>
          </div>
          <div className="rounded-xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
            <div className="text-xs font-semibold uppercase tracking-wider text-amber-500 mb-1">
              Phase 5
            </div>
            <h2 className="font-medium mb-1">Panel Upgrade Planner</h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              Side-by-side swap mapping, printable electrician cutover sheet, BOM, and atomic cutover.
            </p>
          </div>
        </div>
      </main>

      <nav className="fixed inset-x-0 bottom-0 z-30 flex border-t border-slate-200 bg-white/95 backdrop-blur-md md:hidden dark:border-slate-800 dark:bg-slate-900/95">
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.key;
          return (
            <button
              key={item.key}
              type="button"
              onClick={() => setActiveTab(item.key)}
              className={`flex flex-1 flex-col items-center justify-center gap-1 py-2.5 text-[11px] font-medium ${
                active ? 'text-amber-500' : 'text-slate-500 dark:text-slate-400'
              }`}
            >
              <Icon className="h-4 w-4" />
              {item.label}
            </button>
          );
        })}
      </nav>

      {showPasswordModal && (
        <ChangePasswordModal onClose={() => setShowPasswordModal(false)} />
      )}
    </div>
  );
}
