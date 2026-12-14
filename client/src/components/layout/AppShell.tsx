import { useCallback, useEffect, useRef, useState } from 'react';
import {
  Archive,
  ArrowLeftRight,
  Cpu,
  KeyRound,
  Layers,
  LogOut,
  Moon,
  Route,
  Search,
  Sun,
  Zap,
} from 'lucide-react';
import { ChangePasswordModal } from '../auth/ChangePasswordModal';
import { FloorsView } from '../floorplan/FloorsView';
import { PanelsView } from '../panel/PanelsView';
import { BackupModal } from '../settings/BackupModal';
import { SplitTraceView } from '../trace/SplitTraceView';
import { UpgradePlanner } from '../upgrades/UpgradePlanner';
import { SearchPalette } from './SearchPalette';

import { logout } from '../../api/auth';
import { getInitialDarkMode, saveTheme } from '../../utils/theme';

type TabKey = 'panels' | 'floors' | 'trace' | 'upgrades';

interface AppShellProps {
  username: string;
  version: string | null;
  onLoggedOut: () => void;
}

export function AppShell({ username, version, onLoggedOut }: AppShellProps) {
  const [activeTab, setActiveTab] = useState<TabKey>('panels');
  const jumpSeqRef = useRef(0);
  const [panelJump, setPanelJump] = useState<{
    panelId: string;
    breakerId: string | null;
    accessoryId?: string | null;
    nonce: number;
  } | null>(null);
  const [floorJump, setFloorJump] = useState<{
    floorId: string;
    fixtureId: string | null;
    roomId?: string | null;
    nonce: number;
  } | null>(null);
  const [refreshNonce, setRefreshNonce] = useState(0);

  const handlePanelJumpConsumed = useCallback((nonce: number) => {
    setPanelJump((prev) => (prev && prev.nonce === nonce ? null : prev));
  }, []);

  const handleFloorJumpConsumed = useCallback((nonce: number) => {
    setFloorJump((prev) => (prev && prev.nonce === nonce ? null : prev));
  }, []);

  function handleSelectTab(tab: TabKey) {
    if (tab !== activeTab) {
      setPanelJump(null);
      setFloorJump(null);
    }
    setActiveTab(tab);
  }

  const [darkMode, setDarkMode] = useState<boolean>(() => getInitialDarkMode());
  const [showPasswordModal, setShowPasswordModal] = useState(false);
  const [showSearch, setShowSearch] = useState(false);
  const [showBackup, setShowBackup] = useState(false);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', darkMode);
  }, [darkMode]);

  function handleToggleTheme() {
    const next = !darkMode;
    setDarkMode(next);
    saveTheme(next);
  }

  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setShowSearch((prev) => !prev);
      }
    }
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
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
    { key: 'trace', label: 'Trace', icon: Route },
    { key: 'upgrades', label: 'Upgrades', icon: ArrowLeftRight },
  ];

  return (
    <div className="min-h-screen bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100 pb-20 md:pb-0">
      <header className="no-print sticky top-0 z-30 border-b border-slate-200 bg-white/90 backdrop-blur-md dark:border-slate-800 dark:bg-slate-900/90">
        <div className="mx-auto flex h-14 max-w-7xl items-center justify-between gap-2 px-3 sm:px-4">
          <div className="flex min-w-0 items-center gap-2 sm:gap-3">
            <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-amber-500/15 text-amber-600 ring-1 ring-amber-500/30 dark:text-amber-400">
              <Zap className="h-4 w-4" />
            </div>
            <div className="flex min-w-0 items-baseline gap-2">
              <span className="whitespace-nowrap text-sm sm:text-base font-semibold tracking-tight">
                Home Breaker Panel
              </span>
              {version && (
                <span className="hidden sm:inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2 py-0.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-400">
                  <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
                  v{version}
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
                  onClick={() => handleSelectTab(item.key)}
                  className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                    active
                      ? 'bg-amber-500/15 text-amber-700 dark:text-amber-400'
                      : 'text-slate-600 hover:bg-slate-100 dark:text-slate-400 dark:hover:bg-slate-800'
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" />
                  {item.label}
                </button>
              );
            })}
          </nav>

          <div className="flex shrink-0 items-center gap-1 sm:gap-2">
            <button
              type="button"
              onClick={() => setShowSearch(true)}
              className="hidden md:inline-flex items-center gap-1.5 rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
              title="Search (Cmd/Ctrl+K)"
            >
              <Search className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">Search</span>
              <kbd className="hidden lg:inline rounded-sm bg-slate-200 px-1 text-[10px] font-mono text-slate-600 dark:bg-slate-800 dark:text-slate-400">
                ⌘K
              </kbd>
            </button>

            <button
              type="button"
              onClick={() => setShowBackup(true)}
              className="rounded-lg border border-slate-200 p-1.5 text-slate-600 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
              title="Backup & Restore"
              aria-label="Backup & Restore"
            >
              <Archive className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={handleToggleTheme}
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
              title={`Account (${username})`}
              aria-label="Change password"
            >
              <KeyRound className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={handleLogout}
              title="Sign Out"
              aria-label="Sign Out"
              className="flex items-center gap-1.5 rounded-lg border border-slate-200 px-2 sm:px-2.5 py-1.5 text-xs font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-700 dark:text-slate-200 dark:hover:bg-slate-800"
            >
              <LogOut className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">Sign Out</span>
            </button>
          </div>
        </div>
      </header>

      <main
        className={`mx-auto px-4 py-6 ${
          activeTab === 'trace' ? 'max-w-[1680px]' : 'max-w-7xl'
        }`}
      >
        {activeTab === 'panels' && (
          <PanelsView
            key={`panels-${refreshNonce}`}
            initialPanelId={panelJump?.panelId ?? null}
            initialSelectedBreakerId={panelJump?.breakerId ?? null}
            initialSelectedAccessoryId={panelJump?.accessoryId ?? null}
            jumpNonce={panelJump?.nonce ?? null}
            onJumpConsumed={handlePanelJumpConsumed}
          />
        )}

        {activeTab === 'floors' && (
          <FloorsView
            key={`floors-${refreshNonce}`}
            initialFloorId={floorJump?.floorId ?? null}
            initialSelectedFixtureId={floorJump?.fixtureId ?? null}
            initialSelectedRoomId={floorJump?.roomId ?? null}
            jumpNonce={floorJump?.nonce ?? null}
            onJumpConsumed={handleFloorJumpConsumed}
            onOpenPanel={(panelId, breakerId = null) => {
              setPanelJump({
                panelId,
                breakerId,
                accessoryId: null,
                nonce: ++jumpSeqRef.current,
              });
              setActiveTab('panels');
            }}
          />
        )}

        {activeTab === 'trace' && (
          <SplitTraceView
            key={`trace-${refreshNonce}`}
            initialPanelId={panelJump?.panelId ?? null}
            initialBreakerId={panelJump?.breakerId ?? null}
            initialFloorId={floorJump?.floorId ?? null}
            initialFixtureId={floorJump?.fixtureId ?? null}
            panelJumpNonce={panelJump?.nonce ?? null}
            floorJumpNonce={floorJump?.nonce ?? null}
            onPanelJumpConsumed={handlePanelJumpConsumed}
            onFloorJumpConsumed={handleFloorJumpConsumed}
          />
        )}

        {activeTab === 'upgrades' && (
          <UpgradePlanner
            onMutatedLiveData={() => setRefreshNonce((n) => n + 1)}
          />
        )}
      </main>

      <nav className="no-print fixed inset-x-0 bottom-0 z-30 flex border-t border-slate-200 bg-white/95 backdrop-blur-md md:hidden dark:border-slate-800 dark:bg-slate-900/95">
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.key;
          return (
            <button
              key={item.key}
              type="button"
              onClick={() => handleSelectTab(item.key)}
              className={`flex flex-1 flex-col items-center justify-center gap-1 py-2.5 text-[11px] font-medium ${
                active ? 'text-amber-700 dark:text-amber-400' : 'text-slate-600 dark:text-slate-400'
              }`}
            >
              <Icon className="h-4 w-4" />
              {item.label}
            </button>
          );
        })}
        <button
          type="button"
          onClick={() => setShowSearch(true)}
          className="flex flex-1 flex-col items-center justify-center gap-1 py-2.5 text-[11px] font-medium text-slate-600 dark:text-slate-400"
        >
          <Search className="h-4 w-4" />
          Search
        </button>
      </nav>

      {showSearch && (
        <SearchPalette
          onSelectPanel={(panelId, breakerId = null, accessoryId = null) => {
            setPanelJump({
              panelId,
              breakerId,
              accessoryId,
              nonce: ++jumpSeqRef.current,
            });
            setActiveTab('panels');
          }}
          onSelectFloor={(floorId, fixtureId = null, roomId = null) => {
            setFloorJump({
              floorId,
              fixtureId,
              roomId,
              nonce: ++jumpSeqRef.current,
            });
            setActiveTab('floors');
          }}
          onClose={() => setShowSearch(false)}
        />
      )}

      {showBackup && (
        <BackupModal
          onRestored={() => setRefreshNonce((n) => n + 1)}
          onClose={() => setShowBackup(false)}
        />
      )}

      {showPasswordModal && (
        <ChangePasswordModal onClose={() => setShowPasswordModal(false)} />
      )}
    </div>
  );
}
