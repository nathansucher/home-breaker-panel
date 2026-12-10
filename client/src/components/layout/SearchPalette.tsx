import { useEffect, useState } from 'react';
import { Cpu, Layers, MapPin, Search, Wrench, X } from 'lucide-react';
import { SearchResponse, searchAll } from '../../api/searchAndBackup';

interface SearchPaletteProps {
  onSelectPanel: (panelId: string, breakerId?: string | null) => void;
  onSelectFloor: (floorId: string, fixtureId?: string | null) => void;
  onClose: () => void;
}

export function SearchPalette({
  onSelectPanel,
  onSelectFloor,
  onClose,
}: SearchPaletteProps) {
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<SearchResponse | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    const trimmed = query.trim();
    if (!trimmed) {
      setResults(null);
      return;
    }
    const timer = setTimeout(() => {
      setLoading(true);
      searchAll(trimmed)
        .then(setResults)
        .catch(() => setResults(null))
        .finally(() => setLoading(false));
    }, 150);
    return () => clearTimeout(timer);
  }, [query]);

  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      if (e.key === 'Escape') onClose();
    }
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [onClose]);

  const totalHits = results
    ? results.panels.length +
      results.breakers.length +
      results.accessories.length +
      results.rooms.length +
      results.fixtures.length
    : 0;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/75 pt-16 px-4 backdrop-blur-xs"
      onClick={onClose}
    >
      <div
        className="w-full max-w-2xl overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-2xl dark:border-slate-700 dark:bg-slate-900"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-3 border-b border-slate-200 px-4 py-3 dark:border-slate-800">
          <Search className="h-4 w-4 text-amber-500" />
          <input
            autoFocus
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search panels, breakers, outlets, rooms, surge protectors..."
            className="flex-1 bg-transparent text-sm outline-none placeholder:text-slate-400"
          />
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="max-h-[65vh] overflow-y-auto p-3 space-y-3">
          {!query.trim() && (
            <p className="py-8 text-center text-xs text-slate-500">
              Type a keyword like <span className="font-mono">fridge</span>,{' '}
              <span className="font-mono">GFCI</span>,{' '}
              <span className="font-mono">kitchen</span>, or{' '}
              <span className="font-mono">14 AWG</span>.
            </p>
          )}

          {loading && (
            <p className="py-6 text-center text-xs text-slate-400">Searching...</p>
          )}

          {!loading && results && totalHits === 0 && (
            <p className="py-8 text-center text-xs text-slate-500">
              No matches found for &ldquo;{query}&rdquo;.
            </p>
          )}

          {results && results.breakers.length > 0 && (
            <div>
              <div className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                Breakers
              </div>
              {results.breakers.map((b) => (
                <button
                  key={b.id}
                  type="button"
                  onClick={() => {
                    onSelectPanel(b.panel_id, b.id);
                    onClose();
                  }}
                  className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-xs hover:bg-slate-100 dark:hover:bg-slate-800"
                >
                  <div className="flex items-center gap-2.5">
                    <Cpu className="h-3.5 w-3.5 text-amber-500" />
                    <span className="font-semibold">
                      {b.label || 'Unnamed Circuit'}
                    </span>
                    <span className="text-slate-500">
                      {b.panel_name} · #{b.slots_summary}
                    </span>
                  </div>
                  <span className="font-mono text-[11px] text-slate-400">
                    {b.amperage ? `${b.amperage}A` : ''}
                  </span>
                </button>
              ))}
            </div>
          )}

          {results && results.fixtures.length > 0 && (
            <div>
              <div className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                Fixtures &amp; Pins
              </div>
              {results.fixtures.map((f) => (
                <button
                  key={f.id}
                  type="button"
                  onClick={() => {
                    onSelectFloor(f.floor_id, f.id);
                    onClose();
                  }}
                  className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-xs hover:bg-slate-100 dark:hover:bg-slate-800"
                >
                  <div className="flex items-center gap-2.5">
                    <MapPin className="h-3.5 w-3.5 text-sky-400" />
                    <span className="font-semibold">{f.name}</span>
                    <span className="text-slate-500">
                      {f.floor_name}
                      {f.room_name ? ` · ${f.room_name}` : ''}
                    </span>
                  </div>
                  {f.breaker_slots_summary && (
                    <span className="text-[11px] text-amber-500 font-medium">
                      #{f.breaker_slots_summary} {f.breaker_label || ''}
                    </span>
                  )}
                </button>
              ))}
            </div>
          )}

          {results && results.rooms.length > 0 && (
            <div>
              <div className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                Rooms
              </div>
              {results.rooms.map((r) => (
                <button
                  key={r.id}
                  type="button"
                  onClick={() => {
                    onSelectFloor(r.floor_id, null);
                    onClose();
                  }}
                  className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-xs hover:bg-slate-100 dark:hover:bg-slate-800"
                >
                  <Layers className="h-3.5 w-3.5 text-emerald-400" />
                  <span className="font-semibold">{r.name}</span>
                  <span className="text-slate-500">{r.floor_name}</span>
                </button>
              ))}
            </div>
          )}

          {results && results.panels.length > 0 && (
            <div>
              <div className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                Panels
              </div>
              {results.panels.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => {
                    onSelectPanel(p.id, null);
                    onClose();
                  }}
                  className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-xs hover:bg-slate-100 dark:hover:bg-slate-800"
                >
                  <Cpu className="h-3.5 w-3.5 text-indigo-400" />
                  <span className="font-semibold">{p.name}</span>
                  <span className="text-slate-500">{p.location}</span>
                </button>
              ))}
            </div>
          )}

          {results && results.accessories.length > 0 && (
            <div>
              <div className="px-2 pb-1 text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                Panel Accessories
              </div>
              {results.accessories.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  onClick={() => {
                    onSelectPanel(a.panel_id, null);
                    onClose();
                  }}
                  className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left text-xs hover:bg-slate-100 dark:hover:bg-slate-800"
                >
                  <Wrench className="h-3.5 w-3.5 text-amber-400" />
                  <span className="font-semibold">{a.name}</span>
                  <span className="text-slate-500">{a.panel_name}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
