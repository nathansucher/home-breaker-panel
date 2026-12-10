import { useCallback, useEffect, useState } from 'react';
import { AuthStatus, getAuthStatus } from './api/auth';
import { LoginScreen } from './components/auth/LoginScreen';
import { SetupScreen } from './components/auth/SetupScreen';
import { AppShell } from './components/layout/AppShell';

export function App() {
  const [status, setStatus] = useState<AuthStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refreshStatus = useCallback(async () => {
    try {
      setError(null);
      const next = await getAuthStatus();
      setStatus(next);
    } catch {
      setError('Unable to connect to the Home Breaker Panel backend.');
    }
  }, []);

  useEffect(() => {
    refreshStatus();
  }, [refreshStatus]);

  if (error) {
    return (
      <div className="min-h-screen flex flex-col items-center justify-center bg-slate-950 px-4 text-slate-100">
        <p className="mb-4 text-sm text-red-400">{error}</p>
        <button
          type="button"
          onClick={refreshStatus}
          className="rounded-lg bg-amber-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400"
        >
          Retry
        </button>
      </div>
    );
  }

  if (!status) {
    return (
      <div className="min-h-screen flex items-center justify-center bg-slate-950 text-sm text-slate-400">
        Loading Home Breaker Panel...
      </div>
    );
  }

  if (!status.initialized) {
    return (
      <SetupScreen
        onSuccess={(username) =>
          setStatus({ initialized: true, authenticated: true, username })
        }
      />
    );
  }

  if (!status.authenticated || !status.username) {
    return (
      <LoginScreen
        onSuccess={(username) =>
          setStatus({ initialized: true, authenticated: true, username })
        }
      />
    );
  }

  return (
    <AppShell
      username={status.username}
      onLoggedOut={() =>
        setStatus({ initialized: true, authenticated: false, username: null })
      }
    />
  );
}

export default App;
