import { useCallback, useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  Cpu,
  Flame,
  Info,
  Plus,
  Printer,
  Settings2,
  ShieldAlert,
} from 'lucide-react';
import { getPanel, listPanels } from '../../api/panels';
import { ApiError } from '../../api/client';
import { Breaker, BusSection, PanelDetail, PanelSummary } from '../../types/panel';
import { AccessoriesDrawer } from './AccessoriesDrawer';
import { BreakerEditorModal } from './BreakerEditorModal';
import { PanelBoard } from './PanelBoard';
import { PanelEditorModal } from './PanelEditorModal';
import { PrintDirectory } from './PrintDirectory';

interface PanelsViewProps {
  initialPanelId?: string | null;
  initialSelectedBreakerId?: string | null;
  jumpNonce?: number | null;
  onJumpConsumed?: (nonce: number) => void;
}

export function PanelsView({
  initialPanelId = null,
  initialSelectedBreakerId = null,
  jumpNonce = null,
  onJumpConsumed,
}: PanelsViewProps = {}) {
  const [panels, setPanels] = useState<PanelSummary[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(initialPanelId);
  const [highlightedBreakerId, setHighlightedBreakerId] = useState<string | null>(
    initialSelectedBreakerId
  );
  const [detail, setDetail] = useState<PanelDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [generatorOnly, setGeneratorOnly] = useState(false);
  const [showPrintDirectory, setShowPrintDirectory] = useState(false);
  const [showPanelModal, setShowPanelModal] = useState<'create' | 'edit' | null>(null);
  const [breakerModalState, setBreakerModalState] = useState<{
    breaker: Breaker | null;
    slot: number;
    half: 'A' | 'B';
    busSection: BusSection;
  } | null>(null);

  const refreshSeqRef = useRef(0);
  const didLoadRef = useRef(false);
  const appliedJumpNonceRef = useRef<number | null>(null);

  const refreshAll = useCallback(async (preferPanelId?: string | null) => {
    const seq = ++refreshSeqRef.current;
    try {
      setError(null);
      const list = await listPanels('active');
      if (seq !== refreshSeqRef.current) return;
      setPanels(list);

      const targetId =
        preferPanelId && list.some((p) => p.id === preferPanelId)
          ? preferPanelId
          : list[0]?.id ?? null;

      setSelectedId(targetId);
      if (targetId) {
        const d = await getPanel(targetId);
        if (seq !== refreshSeqRef.current) return;
        setDetail(d);
      } else {
        setDetail(null);
      }
    } catch (err) {
      if (seq === refreshSeqRef.current) {
        setError(err instanceof ApiError ? err.message : 'Failed to load panels.');
      }
    } finally {
      if (seq === refreshSeqRef.current) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    if (jumpNonce != null) {
      if (appliedJumpNonceRef.current === jumpNonce) return;
      appliedJumpNonceRef.current = jumpNonce;
      didLoadRef.current = true;
      refreshAll(initialPanelId);
      setHighlightedBreakerId(initialSelectedBreakerId);
      onJumpConsumed?.(jumpNonce);
      return;
    }

    if (!didLoadRef.current) {
      didLoadRef.current = true;
      refreshAll(initialPanelId);
      setHighlightedBreakerId(initialSelectedBreakerId);
    }
  }, [refreshAll, initialPanelId, initialSelectedBreakerId, jumpNonce, onJumpConsumed]);

  async function selectPanel(id: string) {
    const seq = ++refreshSeqRef.current;
    setSelectedId(id);
    setHighlightedBreakerId(null);
    try {
      const d = await getPanel(id);
      if (seq !== refreshSeqRef.current) return;
      setDetail(d);
    } catch (err) {
      if (seq === refreshSeqRef.current) {
        setError(err instanceof ApiError ? err.message : 'Failed to load panel.');
      }
    }
  }

  if (loading) {
    return (
      <div className="py-12 text-center text-sm text-slate-400">
        Loading electrical panels...
      </div>
    );
  }

  return (
    <div className="space-y-4">
      {/* Top Panel Selector & Actions */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          {panels.map((p) => {
            const active = p.id === selectedId;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => selectPanel(p.id)}
                className={`inline-flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium transition ${
                  active
                    ? 'border-amber-500 bg-amber-500/15 text-amber-600 dark:text-amber-300'
                    : 'border-slate-200 bg-white text-slate-700 hover:border-slate-300 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'
                }`}
              >
                <Cpu className="h-3.5 w-3.5" />
                <span>{p.name}</span>
                <span className="rounded-sm bg-slate-200 px-1.5 py-0.5 text-[10px] font-mono dark:bg-slate-800">
                  {p.used_slots}/{p.total_slots}
                </span>
              </button>
            );
          })}

          <button
            type="button"
            onClick={() => setShowPanelModal('create')}
            className="inline-flex items-center gap-1.5 rounded-xl bg-amber-500 px-3 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400"
          >
            <Plus className="h-3.5 w-3.5" />
            Add Panel
          </button>
        </div>

        {detail && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => setGeneratorOnly((v) => !v)}
              className={`inline-flex items-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-medium transition ${
                generatorOnly
                  ? 'border-emerald-500 bg-emerald-500/15 text-emerald-600 dark:text-emerald-300'
                  : 'border-slate-200 bg-white text-slate-600 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'
              }`}
            >
              <Flame className="h-3.5 w-3.5" />
              Generator-Backed
            </button>

            <button
              type="button"
              onClick={() =>
                setBreakerModalState({
                  breaker: null,
                  slot: 1,
                  half: 'A',
                  busSection: detail.bus_type === 'split_bus' ? 'upper' : 'main',
                })
              }
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <Plus className="h-3.5 w-3.5" />
              Add Breaker
            </button>

            <button
              type="button"
              onClick={() => setShowPrintDirectory(true)}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <Printer className="h-3.5 w-3.5" />
              Print Directory
            </button>

            <button
              type="button"
              onClick={() => setShowPanelModal('edit')}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <Settings2 className="h-3.5 w-3.5" />
              Panel Settings
            </button>
          </div>
        )}
      </div>

      {error && (
        <div className="rounded-xl border border-red-500/30 bg-red-500/10 px-4 py-3 text-xs text-red-500 dark:text-red-300">
          {error}
        </div>
      )}

      {!detail ? (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-12 text-center dark:border-slate-800 dark:bg-slate-900">
          <Cpu className="mx-auto mb-3 h-10 w-10 text-amber-500/80" />
          <h2 className="text-base font-semibold mb-1">No Electrical Panels Yet</h2>
          <p className="mx-auto mb-5 max-w-md text-xs text-slate-500 dark:text-slate-400">
            Create your first panel—start with a Bulldog Pushmatic split-bus preset, a modern 200A main breaker box, or a garage subpanel.
          </p>
          <button
            type="button"
            onClick={() => setShowPanelModal('create')}
            className="inline-flex items-center gap-1.5 rounded-xl bg-amber-500 px-4 py-2.5 text-xs font-semibold text-slate-950 hover:bg-amber-400"
          >
            <Plus className="h-4 w-4" />
            Create First Panel
          </button>
        </div>
      ) : (
        <>
          {/* Split-bus safety banner */}
          {detail.bus_type === 'split_bus' && (
            <div className="flex items-start gap-2.5 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-xs text-amber-800 dark:text-amber-200">
              <ShieldAlert className="h-4 w-4 shrink-0 mt-0.5 text-amber-500" />
              <div>
                <span className="font-bold uppercase tracking-wide">
                  SPLIT-BUS: Multiple Mains — Turn off ALL upper disconnects.
                </span>{' '}
                Turning off the Lower-Bus Main only de-energizes the lower section; upper-section breakers and lugs remain live from the utility meter.
              </div>
            </div>
          )}

          {/* Electrical / NEC Sanity Warnings */}
          {detail.warnings.length > 0 && (
            <div className="space-y-1.5 rounded-xl border border-slate-200 bg-white p-3.5 dark:border-slate-800 dark:bg-slate-900">
              <div className="text-xs font-semibold text-slate-600 dark:text-slate-300">
                Electrical &amp; NEC Sanity Checks ({detail.warnings.length})
              </div>
              {detail.warnings.map((w, i) => (
                <div
                  key={`${w.code}-${i}`}
                  className={`flex items-start gap-2 rounded-lg px-2.5 py-1.5 text-xs ${
                    w.code === 'circuit_overload'
                      ? 'bg-red-500/10 text-red-600 dark:text-red-300'
                      : w.severity === 'warning'
                        ? 'bg-amber-500/10 text-amber-700 dark:text-amber-300'
                        : 'bg-sky-500/10 text-sky-700 dark:text-sky-300'
                  }`}
                >
                  {w.severity === 'warning' ? (
                    <AlertTriangle className="h-3.5 w-3.5 shrink-0 mt-0.5" />
                  ) : (
                    <Info className="h-3.5 w-3.5 shrink-0 mt-0.5" />
                  )}
                  <span>{w.message}</span>
                </div>
              ))}
            </div>
          )}

          <div className="grid gap-6 lg:grid-cols-[minmax(0,2fr)_minmax(300px,1fr)] items-start">
            <PanelBoard
              panel={detail}
              warnings={detail.warnings}
              selectedBreakerId={highlightedBreakerId}
              generatorOnlyFilter={generatorOnly}
              onSelectBreaker={(breaker) =>
                setBreakerModalState({
                  breaker,
                  slot: breaker.slots[0]?.slot_number ?? 1,
                  half: breaker.slots[0]?.half_slot ?? 'A',
                  busSection: breaker.bus_section,
                })
              }
              onClickEmptySlot={(slot, half, busSection) =>
                setBreakerModalState({
                  breaker: null,
                  slot,
                  half,
                  busSection,
                })
              }
              onJumpToPanel={(pid) => selectPanel(pid)}
            />

            <div className="space-y-4">
              <AccessoriesDrawer
                key={detail.id}
                panel={detail}
                onChanged={() => refreshAll(detail.id)}
              />

              {detail.photo_path && (
                <div className="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
                  <div className="mb-2 text-xs font-semibold">Enclosure Photo</div>
                  <img
                    src={`/api/uploads/${encodeURIComponent(detail.photo_path)}`}
                    alt={`${detail.name} enclosure`}
                    className="w-full rounded-xl border border-slate-200 object-contain max-h-72 dark:border-slate-800"
                  />
                </div>
              )}
            </div>
          </div>
        </>
      )}

      {showPanelModal && (
        <PanelEditorModal
          panel={showPanelModal === 'edit' ? detail : null}
          onSaved={(saved) => {
            setShowPanelModal(null);
            refreshAll(saved.id);
          }}
          onPhotoChanged={(updated) => {
            setDetail(updated);
            setPanels((prev) =>
              prev.map((p) =>
                p.id === updated.id ? { ...p, photo_path: updated.photo_path } : p
              )
            );
          }}
          onDeleted={() => {
            setShowPanelModal(null);
            refreshAll(null);
          }}
          onClose={() => setShowPanelModal(null)}
        />
      )}

      {breakerModalState && detail && (
        <BreakerEditorModal
          panel={detail}
          allPanels={panels}
          breaker={breakerModalState.breaker}
          initialSlot={breakerModalState.slot}
          initialHalf={breakerModalState.half}
          initialBusSection={breakerModalState.busSection}
          onSaved={() => {
            setBreakerModalState(null);
            refreshAll(detail.id);
          }}
          onDeleted={() => {
            setBreakerModalState(null);
            refreshAll(detail.id);
          }}
          onClose={() => setBreakerModalState(null)}
        />
      )}

      {showPrintDirectory && detail && (
        <PrintDirectory
          panel={detail}
          onClose={() => setShowPrintDirectory(false)}
        />
      )}
    </div>
  );
}
