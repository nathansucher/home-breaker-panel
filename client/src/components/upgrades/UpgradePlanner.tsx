import { FormEvent, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeftRight,
  CheckCircle2,
  ClipboardCheck,
  PackageCheck,
  Plus,
  Printer,
  RotateCcw,
  Trash2,
  X,
  Zap,
} from 'lucide-react';
import { listPanels } from '../../api/panels';
import {
  carryOverAccessory,
  createUpgrade,
  deleteSourceMapping,
  deleteUpgrade,
  getUpgrade,
  listUpgrades,
  updateUpgrade,
  upsertFixtureOverrides,
  upsertUpgradeMappings,
} from '../../api/upgrades';
import { ApiError } from '../../api/client';
import {
  Breaker,
  BusSection,
  PanelRole,
  PanelSummary,
} from '../../types/panel';
import {
  MappingAction,
  NecChecklist,
  UpgradeDetail,
  UpgradeSummary,
} from '../../types/upgrade';
import { formatSlotSummary } from '../../utils/panelGeometry';
import { AccessoriesDrawer } from '../panel/AccessoriesDrawer';
import { BreakerEditorModal } from '../panel/BreakerEditorModal';
import { PanelBoard } from '../panel/PanelBoard';
import { CutoverConfirmModal } from './CutoverConfirmModal';
import { CutoverSheetPrint } from './CutoverSheetPrint';
import { ShoppingListModal } from './ShoppingListModal';

interface UpgradePlannerProps {
  onMutatedLiveData?: () => void;
}

const EMPTY_CHECKLIST: NecChecklist = {
  spd_230_67: false,
  ext_disconnect_230_85: false,
  grounding_rods: false,
  permit_pulled: false,
};

function parseChecklist(raw: string | undefined): NecChecklist {
  try {
    const parsed = JSON.parse(raw || '{}');
    return {
      spd_230_67: Boolean(parsed.spd_230_67),
      ext_disconnect_230_85: Boolean(parsed.ext_disconnect_230_85),
      grounding_rods: Boolean(parsed.grounding_rods),
      permit_pulled: Boolean(parsed.permit_pulled),
    };
  } catch {
    return { ...EMPTY_CHECKLIST };
  }
}

function checklistsEqual(a: NecChecklist, b: NecChecklist): boolean {
  return (
    a.spd_230_67 === b.spd_230_67 &&
    a.ext_disconnect_230_85 === b.ext_disconnect_230_85 &&
    a.grounding_rods === b.grounding_rods &&
    a.permit_pulled === b.permit_pulled
  );
}

export function UpgradePlanner({ onMutatedLiveData }: UpgradePlannerProps) {
  const [upgrades, setUpgrades] = useState<UpgradeSummary[]>([]);
  const [activePanels, setActivePanels] = useState<PanelSummary[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [detail, setDetail] = useState<UpgradeDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [showCreateModal, setShowCreateModal] = useState(false);
  const [showBom, setShowBom] = useState(false);
  const [showCutoverSheet, setShowCutoverSheet] = useState(false);
  const [cutoverModalMode, setCutoverModalMode] = useState<
    'cutover' | 'revert' | null
  >(null);

  const [targetBreakerModal, setTargetBreakerModal] = useState<{
    breaker: Breaker | null;
    slot: number;
    half: 'A' | 'B';
    busSection: BusSection;
  } | null>(null);

  // Local editable checklist & notes synced from detail
  const [checklist, setChecklist] = useState<NecChecklist>({ ...EMPTY_CHECKLIST });
  const [electricianNotes, setElectricianNotes] = useState('');
  const [savingMeta, setSavingMeta] = useState(false);
  const [metaSaveStatus, setMetaSaveStatus] = useState<'idle' | 'saving' | 'saved'>('idle');
  const [flushingBeforeOpen, setFlushingBeforeOpen] = useState(false);

  const detailRef = useRef<UpgradeDetail | null>(null);
  detailRef.current = detail;
  const checklistRef = useRef<NecChecklist>(checklist);
  const notesRef = useRef<string>(electricianNotes);
  const pendingMetaPromiseRef = useRef<Promise<boolean> | null>(null);
  const metaSaveSeqRef = useRef(0);
  const rowFlushersRef = useRef(new Map<string, () => Promise<boolean>>());

  const registerRowFlusher = useCallback(
    (sourceBreakerId: string, flusher: (() => Promise<boolean>) | null) => {
      if (flusher) {
        rowFlushersRef.current.set(sourceBreakerId, flusher);
      } else {
        rowFlushersRef.current.delete(sourceBreakerId);
      }
    },
    []
  );

  const refreshAll = useCallback(async (preferId?: string | null) => {
    try {
      setError(null);
      const [uList, pList] = await Promise.all([
        listUpgrades(),
        listPanels('active'),
      ]);
      setUpgrades(uList);
      setActivePanels(pList);

      const targetId =
        preferId && uList.some((u) => u.id === preferId)
          ? preferId
          : uList[0]?.id ?? null;
      setSelectedId(targetId);

      if (targetId) {
        const d = await getUpgrade(targetId);
        detailRef.current = d;
        setDetail(d);
        const parsedChecklist = parseChecklist(d.checklist_json);
        checklistRef.current = parsedChecklist;
        notesRef.current = d.electrician_notes;
        setChecklist(parsedChecklist);
        setElectricianNotes(d.electrician_notes);
        setMetaSaveStatus('idle');
      } else {
        detailRef.current = null;
        setDetail(null);
        checklistRef.current = { ...EMPTY_CHECKLIST };
        notesRef.current = '';
        setChecklist({ ...EMPTY_CHECKLIST });
        setElectricianNotes('');
        setMetaSaveStatus('idle');
      }
    } catch (err) {
      setError(
        err instanceof ApiError ? err.message : 'Failed to load upgrade plans.'
      );
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refreshAll();
  }, [refreshAll]);

  const persistMeta = useCallback(
    (nextChecklist: NecChecklist, nextNotes: string): Promise<boolean> => {
      const current = detailRef.current;
      if (!current) return Promise.resolve(true);

      const seq = ++metaSaveSeqRef.current;
      setSavingMeta(true);
      setMetaSaveStatus('saving');
      setError(null);

      const run = (async () => {
        try {
          const updated = await updateUpgrade(current.id, {
            name: current.name,
            status: current.status === 'ready' ? 'ready' : 'draft',
            target_date: current.target_date,
            electrician_notes: nextNotes,
            checklist_json: JSON.stringify(nextChecklist),
          });
          if (seq === metaSaveSeqRef.current) {
            detailRef.current = updated;
            setDetail(updated);
            setMetaSaveStatus('saved');
          }
          return true;
        } catch (err) {
          setError(err instanceof ApiError ? err.message : 'Failed to save checklist.');
          if (seq === metaSaveSeqRef.current) {
            setMetaSaveStatus('idle');
          }
          return false;
        } finally {
          if (seq === metaSaveSeqRef.current) {
            setSavingMeta(false);
          }
        }
      })();

      pendingMetaPromiseRef.current = run.finally(() => {
        if (pendingMetaPromiseRef.current === run) {
          pendingMetaPromiseRef.current = null;
        }
      });

      return pendingMetaPromiseRef.current;
    },
    []
  );

  const flushPendingChanges = useCallback(async (): Promise<boolean> => {
    if (pendingMetaPromiseRef.current) {
      const ok = await pendingMetaPromiseRef.current;
      if (!ok) return false;
    }

    const latest = detailRef.current;
    const locked = latest?.status === 'completed' || latest?.status === 'cancelled';
    if (latest && !locked) {
      const latestPersisted = parseChecklist(latest.checklist_json);
      if (
        notesRef.current !== latest.electrician_notes ||
        !checklistsEqual(checklistRef.current, latestPersisted)
      ) {
        const ok = await persistMeta(checklistRef.current, notesRef.current);
        if (!ok) return false;
      }
    }

    const rowResults = await Promise.all(
      Array.from(rowFlushersRef.current.values()).map((fn) => fn())
    );
    return rowResults.every(Boolean);
  }, [persistMeta]);

  async function selectUpgrade(id: string) {
    if (id !== selectedId) {
      await flushPendingChanges();
    }
    setSelectedId(id);
    await refreshAll(id);
  }

  async function handleSaveMeta() {
    await persistMeta(checklistRef.current, notesRef.current);
  }

  async function handleOpenCutoverSheet() {
    setFlushingBeforeOpen(true);
    try {
      const ok = await flushPendingChanges();
      if (ok) {
        setShowCutoverSheet(true);
      }
    } finally {
      setFlushingBeforeOpen(false);
    }
  }

  async function handleOpenCutoverModal(mode: 'cutover' | 'revert') {
    if (mode === 'cutover') {
      setFlushingBeforeOpen(true);
      try {
        const ok = await flushPendingChanges();
        if (ok) {
          setCutoverModalMode('cutover');
        }
      } finally {
        setFlushingBeforeOpen(false);
      }
    } else {
      setCutoverModalMode('revert');
    }
  }

  async function handleDeleteUpgrade() {
    if (!detail) return;
    try {
      await deleteUpgrade(detail.id);
      await refreshAll(null);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to delete upgrade.');
    }
  }

  async function handleCarryOverAccessory(sourceAccId: string) {
    if (!detail) return;
    try {
      await carryOverAccessory(detail.id, {
        source_accessory_id: sourceAccId,
        target_breaker_id: null,
      });
      await refreshAll(detail.id);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to carry over accessory.');
    }
  }

  async function handleOverrideChange(
    fixtureId: string,
    targetBreakerId: string | null
  ) {
    if (!detail) return;
    try {
      const updated = await upsertFixtureOverrides(detail.id, [
        { fixture_id: fixtureId, target_breaker_id: targetBreakerId },
      ]);
      setDetail(updated);
    } catch (err) {
      setError(
        err instanceof ApiError ? err.message : 'Failed to update fixture assignment.'
      );
    }
  }

  const isLocked =
    detail?.status === 'completed' || detail?.status === 'cancelled';

  const persistedChecklist = useMemo(
    () => parseChecklist(detail?.checklist_json),
    [detail?.checklist_json]
  );

  const isMetaDirty = Boolean(
    detail &&
      !isLocked &&
      (electricianNotes !== detail.electrician_notes ||
        !checklistsEqual(checklist, persistedChecklist))
  );

  if (loading) {
    return (
      <div className="py-12 text-center text-sm text-slate-400">
        Loading panel upgrade plans...
      </div>
    );
  }

  const carriedSourceIds = new Set(
    detail?.target_panel.accessories
      .map((a) => a.source_accessory_id)
      .filter((id): id is string => Boolean(id)) ?? []
  );

  return (
    <div className="space-y-4">
      {/* Top Upgrade Selector Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          {upgrades.map((u) => {
            const active = u.id === selectedId;
            return (
              <button
                key={u.id}
                type="button"
                onClick={() => selectUpgrade(u.id)}
                className={`inline-flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium transition ${
                  active
                    ? 'border-amber-500 bg-amber-500/15 text-amber-600 dark:text-amber-300'
                    : 'border-slate-200 bg-white text-slate-700 hover:border-slate-300 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-300'
                }`}
              >
                <ArrowLeftRight className="h-3.5 w-3.5" />
                <span>{u.name}</span>
                <span
                  className={`rounded-sm px-1.5 py-0.5 text-[10px] font-bold uppercase ${
                    u.status === 'completed'
                      ? 'bg-emerald-500/20 text-emerald-500'
                      : u.status === 'cancelled'
                        ? 'bg-slate-500/20 text-slate-400'
                        : 'bg-amber-500/20 text-amber-500'
                  }`}
                >
                  {u.status}
                </span>
              </button>
            );
          })}

          <button
            type="button"
            disabled={activePanels.length === 0}
            onClick={() => setShowCreateModal(true)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-amber-500 px-3 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-50"
          >
            <Plus className="h-3.5 w-3.5" />
            Plan Panel Upgrade
          </button>
        </div>

        {detail && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => setShowBom(true)}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <PackageCheck className="h-3.5 w-3.5" />
              Shopping List (BOM)
            </button>

            <button
              type="button"
              disabled={flushingBeforeOpen}
              onClick={handleOpenCutoverSheet}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-300 bg-white px-3 py-2 text-xs font-medium hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <Printer className="h-3.5 w-3.5" />
              Cutover Sheet
            </button>

            {detail.status === 'completed' && detail.has_revert_snapshot ? (
              <button
                type="button"
                onClick={() => handleOpenCutoverModal('revert')}
                className="inline-flex items-center gap-1.5 rounded-xl bg-amber-500 px-3 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400"
              >
                <RotateCcw className="h-3.5 w-3.5" />
                Revert Cutover
              </button>
            ) : !isLocked ? (
              <button
                type="button"
                disabled={flushingBeforeOpen}
                onClick={() => handleOpenCutoverModal('cutover')}
                className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-500 px-3 py-2 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-50"
              >
                <CheckCircle2 className="h-3.5 w-3.5" />
                Execute Cutover
              </button>
            ) : null}

            {detail.status !== 'completed' && (
              <button
                type="button"
                onClick={handleDeleteUpgrade}
                className="rounded-xl border border-red-500/30 p-2 text-red-500 hover:bg-red-500/10"
                title="Delete Upgrade Plan"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        )}
      </div>

      {error && (
        <div className="rounded-xl border border-red-500/30 bg-red-500/10 px-4 py-3 text-xs text-red-500">
          {error}
        </div>
      )}

      {!detail ? (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-12 text-center dark:border-slate-800 dark:bg-slate-900">
          <ArrowLeftRight className="mx-auto mb-3 h-10 w-10 text-amber-500/80" />
          <h2 className="text-base font-semibold mb-1">No Panel Upgrade Plans Yet</h2>
          <p className="mx-auto mb-5 max-w-md text-xs text-slate-500 dark:text-slate-400">
            Plan a swap from an existing panel (like a Bulldog Pushmatic split-bus) to a modern 200A load center—with side-by-side mapping, BOM, cutover sheet, and atomic fixture remapping.
          </p>
          <button
            type="button"
            disabled={activePanels.length === 0}
            onClick={() => setShowCreateModal(true)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-amber-500 px-4 py-2.5 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-50"
          >
            <Plus className="h-4 w-4" />
            {activePanels.length === 0
              ? 'Create an Active Panel First'
              : 'Plan First Panel Upgrade'}
          </button>
        </div>
      ) : (
        <>
          {/* Drift & Swap Warnings */}
          {detail.unmapped_source_breaker_ids.length > 0 && !isLocked && (
            <div className="flex items-start gap-2.5 rounded-xl border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-xs text-amber-700 dark:text-amber-200">
              <AlertTriangle className="h-4 w-4 shrink-0 mt-0.5 text-amber-500" />
              <span>
                <strong>{detail.unmapped_source_breaker_ids.length}</strong> source circuit(s) are unmapped. Map or retire every live circuit before executing cutover.
              </span>
            </div>
          )}

          {detail.warnings.length > 0 && (
            <div className="space-y-1.5 rounded-xl border border-slate-200 bg-white p-3.5 dark:border-slate-800 dark:bg-slate-900">
              <div className="text-xs font-semibold text-slate-600 dark:text-slate-300">
                Swap Guardrails &amp; Warnings ({detail.warnings.length})
              </div>
              {detail.warnings.map((w, i) => (
                <div
                  key={i}
                  className={`rounded-lg px-2.5 py-1.5 text-xs ${
                    w.severity === 'warning'
                      ? 'bg-amber-500/10 text-amber-600 dark:text-amber-300'
                      : 'bg-sky-500/10 text-sky-600 dark:text-sky-300'
                  }`}
                >
                  {w.message}
                </div>
              ))}
            </div>
          )}

          {/* Side-by-Side Mapping Workspace */}
          <div className="grid gap-6 xl:grid-cols-2 items-start">
            {/* Left: Source Circuits + Mapping Controls */}
            <div className="space-y-4">
              <div className="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
                <div className="mb-3 flex items-center justify-between">
                  <div>
                    <h3 className="text-sm font-semibold">
                      Source: {detail.source_panel.name}
                    </h3>
                    <p className="text-[11px] text-slate-500">
                      Map each live circuit to a breaker in {detail.target_panel.name} or mark retired.
                    </p>
                  </div>
                </div>

                <div className="space-y-2.5">
                  {detail.source_panel.breakers
                    .filter((b) => b.device_role !== 'blank')
                    .map((src) => (
                      <SourceBreakerMappingRow
                        key={src.id}
                        upgrade={detail}
                        sourceBreaker={src}
                        locked={Boolean(isLocked)}
                        registerFlusher={registerRowFlusher}
                        onUpdated={(updated) => setDetail(updated)}
                        onError={setError}
                      />
                    ))}
                </div>
              </div>

              {/* Carry Over Existing Accessories */}
              {detail.source_panel.accessories.length > 0 && !isLocked && (
                <div className="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
                  <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-500 mb-2">
                    Carry Over Existing Accessories
                  </h3>
                  <div className="space-y-2">
                    {detail.source_panel.accessories.map((acc) => {
                      const already = carriedSourceIds.has(acc.id);
                      return (
                        <div
                          key={acc.id}
                          className="flex items-center justify-between gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-xs dark:border-slate-800 dark:bg-slate-950/60"
                        >
                          <span>
                            <strong>{acc.name}</strong> ({acc.accessory_type.replace('_', ' ')})
                          </span>
                          <button
                            type="button"
                            disabled={already}
                            onClick={() => handleCarryOverAccessory(acc.id)}
                            className="rounded-lg bg-amber-500/15 px-2.5 py-1 text-[11px] font-semibold text-amber-500 hover:bg-amber-500/25 disabled:opacity-40"
                          >
                            {already ? 'Carried Over' : '+ Carry Over'}
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* Split-Circuit Fixture Assignments */}
              {detail.split_fixtures.length > 0 && (
                <div className="rounded-2xl border border-amber-500/40 bg-white p-4 dark:bg-slate-900">
                  <h3 className="text-sm font-semibold mb-1">
                    Split-Circuit Fixture Assignments ({detail.split_fixtures.length})
                  </h3>
                  <p className="text-[11px] text-slate-500 mb-3">
                    Assign every floor-plan fixture on a split circuit to its new target breaker before cutover.
                  </p>
                  <div className="space-y-2">
                    {detail.split_fixtures.map((sf) => (
                      <div
                        key={sf.fixture_id}
                        className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-200 bg-slate-50 p-2.5 text-xs dark:border-slate-800 dark:bg-slate-950/60"
                      >
                        <div>
                          <span className="font-semibold">{sf.fixture_name}</span>
                          <span className="ml-2 text-[11px] text-slate-500">
                            {sf.floor_name}
                            {sf.room_name ? ` · ${sf.room_name}` : ''} (from {sf.source_breaker_label})
                          </span>
                        </div>
                        <select
                          disabled={Boolean(isLocked)}
                          value={
                            sf.is_explicitly_set
                              ? sf.assigned_target_breaker_id ?? '__unassign__'
                              : ''
                          }
                          onChange={(e) => {
                            const val = e.target.value;
                            if (!val) return;
                            handleOverrideChange(
                              sf.fixture_id,
                              val === '__unassign__' ? null : val
                            );
                          }}
                          className={`rounded-lg border px-2.5 py-1.5 text-xs dark:bg-slate-900 ${
                            sf.is_explicitly_set
                              ? 'border-emerald-500/50'
                              : 'border-red-500/60'
                          }`}
                        >
                          <option value="">— Select Target Breaker —</option>
                          {sf.candidate_target_breaker_ids.map((tid) => {
                            const tb = detail.target_panel.breakers.find(
                              (b) => b.id === tid
                            );
                            if (!tb) return null;
                            return (
                              <option key={tid} value={tid}>
                                #{formatSlotSummary(tb.slots)} · {tb.label || 'Unnamed'} (
                                {tb.amperage ?? '—'}A)
                              </option>
                            );
                          })}
                          <option value="__unassign__">Leave Unassigned</option>
                        </select>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* NEC Pre-Swap Code Checklist & Electrician Notes */}
              <div className="rounded-2xl border border-slate-200 bg-white p-4 space-y-3 dark:border-slate-800 dark:bg-slate-900">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-sm font-semibold">
                    <ClipboardCheck className="h-4 w-4 text-amber-500" />
                    NEC Pre-Swap Code Checklist
                  </div>
                  {!isLocked && (
                    <div className="flex items-center gap-2">
                      {savingMeta ? (
                        <span className="text-[11px] text-slate-400">Saving...</span>
                      ) : isMetaDirty ? (
                        <span className="text-[11px] font-medium text-amber-600 dark:text-amber-400">
                          Unsaved changes
                        </span>
                      ) : metaSaveStatus === 'saved' ? (
                        <span className="text-[11px] font-medium text-emerald-600 dark:text-emerald-400">
                          Saved
                        </span>
                      ) : null}
                      <button
                        type="button"
                        disabled={savingMeta || !isMetaDirty}
                        onClick={handleSaveMeta}
                        className="rounded-lg bg-amber-500 px-3 py-1 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-40"
                      >
                        {savingMeta ? 'Saving...' : 'Save Checklist & Notes'}
                      </button>
                    </div>
                  )}
                </div>

                <div className="grid gap-2 sm:grid-cols-2 text-xs">
                  {(
                    [
                      {
                        key: 'spd_230_67',
                        label: 'Whole-House Type 2 SPD (NEC 230.67)',
                      },
                      {
                        key: 'ext_disconnect_230_85',
                        label: 'Exterior Disconnect / Subpanel N/G Isolation (NEC 230.85)',
                      },
                      {
                        key: 'grounding_rods',
                        label: 'Grounding Electrode System & Bonding',
                      },
                      {
                        key: 'permit_pulled',
                        label: 'Utility / AHJ Permit & Inspection',
                      },
                    ] as const
                  ).map((item) => (
                    <label
                      key={item.key}
                      className="flex items-start gap-2 rounded-lg border border-slate-200 p-2 cursor-pointer dark:border-slate-800"
                    >
                      <input
                        type="checkbox"
                        disabled={Boolean(isLocked)}
                        checked={checklist[item.key]}
                        onChange={(e) => {
                          const nextChecklist = {
                            ...checklistRef.current,
                            [item.key]: e.target.checked,
                          };
                          checklistRef.current = nextChecklist;
                          setChecklist(nextChecklist);
                          void persistMeta(nextChecklist, notesRef.current);
                        }}
                        className="mt-0.5 h-4 w-4"
                      />
                      <span>{item.label}</span>
                    </label>
                  ))}
                </div>

                <div>
                  <label className="mb-1 block text-xs font-medium">
                    Electrician Notes (Entry Direction, Conduit, Utility Pull)
                  </label>
                  <textarea
                    rows={2}
                    disabled={Boolean(isLocked)}
                    value={electricianNotes}
                    onChange={(e) => {
                      notesRef.current = e.target.value;
                      setElectricianNotes(e.target.value);
                    }}
                    onBlur={() => {
                      if (!detail || isLocked) return;
                      if (
                        notesRef.current !== detail.electrician_notes ||
                        !checklistsEqual(checklistRef.current, persistedChecklist)
                      ) {
                        void persistMeta(checklistRef.current, notesRef.current);
                      }
                    }}
                    className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
                  />
                </div>
              </div>
            </div>

            {/* Right: Planned Target Panel Interactive Designer */}
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                <h3 className="text-sm font-semibold">
                  Target Panel ({detail.target_panel.status}): {detail.target_panel.name}
                </h3>
                {!isLocked && (
                  <button
                    type="button"
                    onClick={() =>
                      setTargetBreakerModal({
                        breaker: null,
                        slot: 1,
                        half: 'A',
                        busSection:
                          detail.target_panel.bus_type === 'split_bus'
                            ? 'upper'
                            : 'main',
                      })
                    }
                    className="inline-flex items-center gap-1 rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-amber-400"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    Add Target Breaker
                  </button>
                )}
              </div>

              <PanelBoard
                panel={detail.target_panel}
                warnings={detail.target_panel.warnings}
                onSelectBreaker={(breaker) => {
                  if (isLocked) return;
                  setTargetBreakerModal({
                    breaker,
                    slot: breaker.slots[0]?.slot_number ?? 1,
                    half: breaker.slots[0]?.half_slot ?? 'A',
                    busSection: breaker.bus_section,
                  });
                }}
                onClickEmptySlot={(slot, half, busSection) => {
                  if (isLocked) return;
                  setTargetBreakerModal({
                    breaker: null,
                    slot,
                    half,
                    busSection,
                  });
                }}
              />

              <AccessoriesDrawer
                panel={detail.target_panel}
                readOnly={Boolean(isLocked)}
                onChanged={() => refreshAll(detail.id)}
              />
            </div>
          </div>
        </>
      )}

      {showCreateModal && (
        <CreateUpgradeModal
          activePanels={activePanels}
          onCreated={(created) => {
            setShowCreateModal(false);
            refreshAll(created.id);
          }}
          onClose={() => setShowCreateModal(false)}
        />
      )}

      {targetBreakerModal && detail && (
        <BreakerEditorModal
          panel={detail.target_panel}
          allPanels={activePanels}
          breaker={targetBreakerModal.breaker}
          initialSlot={targetBreakerModal.slot}
          initialHalf={targetBreakerModal.half}
          initialBusSection={targetBreakerModal.busSection}
          onSaved={() => {
            setTargetBreakerModal(null);
            refreshAll(detail.id);
          }}
          onDeleted={() => {
            setTargetBreakerModal(null);
            refreshAll(detail.id);
          }}
          onClose={() => setTargetBreakerModal(null)}
        />
      )}

      {showBom && detail && (
        <ShoppingListModal
          upgradeName={detail.name}
          bom={detail.bom}
          onClose={() => setShowBom(false)}
        />
      )}

      {showCutoverSheet && detail && (
        <CutoverSheetPrint
          upgrade={detail}
          onClose={() => setShowCutoverSheet(false)}
        />
      )}

      {cutoverModalMode && detail && (
        <CutoverConfirmModal
          upgrade={detail}
          mode={cutoverModalMode}
          onCompleted={(updated) => {
            setCutoverModalMode(null);
            refreshAll(updated.id);
            onMutatedLiveData?.();
          }}
          onClose={() => setCutoverModalMode(null)}
        />
      )}
    </div>
  );
}

function SourceBreakerMappingRow({
  upgrade,
  sourceBreaker,
  locked,
  registerFlusher,
  onUpdated,
  onError,
}: {
  upgrade: UpgradeDetail;
  sourceBreaker: Breaker;
  locked: boolean;
  registerFlusher?: (sourceBreakerId: string, flusher: (() => Promise<boolean>) | null) => void;
  onUpdated: (detail: UpgradeDetail) => void;
  onError: (msg: string) => void;
}) {
  const existing = useMemo(
    () => upgrade.mappings.filter((m) => m.source_breaker_id === sourceBreaker.id),
    [upgrade.mappings, sourceBreaker.id]
  );
  const persistedAction: MappingAction = existing[0]?.action ?? 'move';
  const persistedTargets = useMemo(
    () =>
      existing
        .map((m) => m.target_breaker_id)
        .filter((id): id is string => Boolean(id)),
    [existing]
  );
  const persistedNotes = existing[0]?.cutover_notes ?? '';
  const existingKey = useMemo(
    () =>
      existing
        .map(
          (m) =>
            `${m.id}:${m.action}:${m.target_breaker_id ?? ''}:${m.cutover_notes}`
        )
        .join('|'),
    [existing]
  );

  const [action, setAction] = useState<MappingAction>(persistedAction);
  const [targetIds, setTargetIds] = useState<string[]>(persistedTargets);
  const [cutoverNotes, setCutoverNotes] = useState(persistedNotes);
  const [saving, setSaving] = useState(false);

  const actionRef = useRef<MappingAction>(action);
  const targetIdsRef = useRef<string[]>(targetIds);
  const cutoverNotesRef = useRef<string>(cutoverNotes);
  const inFlightSaveRef = useRef<Promise<boolean> | null>(null);
  const persistedRef = useRef({
    isMapped: existing.length > 0,
    action: persistedAction,
    targets: persistedTargets,
    notes: persistedNotes,
    locked,
  });
  persistedRef.current = {
    isMapped: existing.length > 0,
    action: persistedAction,
    targets: persistedTargets,
    notes: persistedNotes,
    locked,
  };

  useEffect(() => {
    actionRef.current = persistedAction;
    targetIdsRef.current = persistedTargets;
    cutoverNotesRef.current = persistedNotes;
    setAction(persistedAction);
    setTargetIds(persistedTargets);
    setCutoverNotes(persistedNotes);
  }, [upgrade.id, sourceBreaker.id, existingKey, persistedAction, persistedTargets, persistedNotes]);

  const isMapped = existing.length > 0;
  const hasSameTargets =
    targetIds.length === persistedTargets.length &&
    targetIds.every((id, idx) => id === persistedTargets[idx]);
  const isRowDirty = isMapped
    ? action !== persistedAction || !hasSameTargets || cutoverNotes !== persistedNotes
    : action === 'retire' || targetIds.length > 0 || cutoverNotes.length > 0;

  const targetChoices = upgrade.target_panel.breakers.filter(
    (b) => b.device_role !== 'blank'
  );

  const saveMapping = useCallback(
    (nextAction: MappingAction, nextTargets: string[], notes: string): Promise<boolean> => {
      if (nextAction !== 'retire' && nextTargets.length === 0) {
        return Promise.resolve(false);
      }

      setSaving(true);
      const run = (async () => {
        try {
          if (nextAction === 'retire') {
            const updated = await upsertUpgradeMappings(upgrade.id, [
              {
                source_breaker_id: sourceBreaker.id,
                target_breaker_id: null,
                action: 'retire',
                cutover_notes: notes,
              },
            ]);
            onUpdated(updated);
          } else {
            const rows = nextTargets.map((tid) => ({
              source_breaker_id: sourceBreaker.id,
              target_breaker_id: tid,
              action: nextAction,
              cutover_notes: notes,
            }));
            const updated = await upsertUpgradeMappings(upgrade.id, rows);
            onUpdated(updated);
          }
          return true;
        } catch (err) {
          onError(err instanceof ApiError ? err.message : 'Failed to save mapping.');
          return false;
        } finally {
          setSaving(false);
        }
      })();

      inFlightSaveRef.current = run.finally(() => {
        if (inFlightSaveRef.current === run) {
          inFlightSaveRef.current = null;
        }
      });

      return inFlightSaveRef.current;
    },
    [upgrade.id, sourceBreaker.id, onUpdated, onError]
  );

  useEffect(() => {
    if (!registerFlusher) return;
    const flushRow = async (): Promise<boolean> => {
      if (inFlightSaveRef.current) {
        const ok = await inFlightSaveRef.current;
        if (!ok) return false;
      }
      const p = persistedRef.current;
      if (p.locked) return true;

      const curAction = actionRef.current;
      const curTargets = targetIdsRef.current;
      const curNotes = cutoverNotesRef.current;
      const sameTargets =
        curTargets.length === p.targets.length &&
        curTargets.every((id, idx) => id === p.targets[idx]);
      const dirty = p.isMapped
        ? curAction !== p.action || !sameTargets || curNotes !== p.notes
        : curAction === 'retire' || curTargets.length > 0;
      if (!dirty) return true;
      if (curAction !== 'retire' && curTargets.length === 0) {
        return true;
      }
      return saveMapping(curAction, curTargets, curNotes);
    };

    registerFlusher(sourceBreaker.id, flushRow);
    return () => registerFlusher(sourceBreaker.id, null);
  }, [registerFlusher, sourceBreaker.id, saveMapping]);

  async function clearMapping() {
    setSaving(true);
    try {
      const updated = await deleteSourceMapping(upgrade.id, sourceBreaker.id);
      onUpdated(updated);
    } catch (err) {
      onError(err instanceof ApiError ? err.message : 'Failed to clear mapping.');
    } finally {
      setSaving(false);
    }
  }

  return (
    <div
      className={`rounded-xl border p-3 text-xs space-y-2 ${
        isMapped
          ? 'border-slate-200 bg-slate-50 dark:border-slate-800 dark:bg-slate-950/60'
          : 'border-amber-500/50 bg-amber-500/5'
      }`}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="font-mono font-bold text-amber-500">
            #{formatSlotSummary(sourceBreaker.slots)}
          </span>
          <span className="font-semibold">
            {sourceBreaker.label || 'Unnamed Circuit'}
          </span>
          <span className="text-slate-500">
            ({sourceBreaker.amperage ?? '—'}A {sourceBreaker.poles}P)
          </span>
          {sourceBreaker.handle_tie_group && (
            <span className="rounded-sm bg-purple-500/15 px-1.5 py-0.2 text-[10px] font-semibold text-purple-400">
              MWBC: {sourceBreaker.handle_tie_group}
            </span>
          )}
          {sourceBreaker.conductor_material === 'aluminum' && (
            <span className="rounded-sm bg-amber-500/20 px-1.5 text-[10px] font-bold text-amber-400">
              AL
            </span>
          )}
          {sourceBreaker.is_grounded === 'no' && (
            <span className="rounded-sm bg-slate-500/20 px-1.5 text-[10px] text-slate-400">
              2-Wire
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          {!locked && saving && (
            <span className="text-[10px] text-slate-400">Saving...</span>
          )}
          {!locked && !saving && isRowDirty && (
            <span className="text-[10px] font-medium text-amber-600 dark:text-amber-400">
              Unsaved
            </span>
          )}
          <span
            className={`rounded-sm px-1.5 py-0.5 text-[10px] font-bold uppercase ${
              isMapped
                ? 'bg-emerald-500/15 text-emerald-500'
                : 'bg-amber-500/20 text-amber-500'
            }`}
          >
            {isMapped ? existing[0].action : 'Unmapped'}
          </span>
        </div>
      </div>

      {!locked && (
        <div className="grid gap-2 sm:grid-cols-[100px_minmax(0,1fr)_auto] items-center">
          <select
            value={action}
            disabled={saving}
            onChange={(e) => {
              const nextAct = e.target.value as MappingAction;
              actionRef.current = nextAct;
              setAction(nextAct);
              if (nextAct === 'retire') {
                targetIdsRef.current = [];
                setTargetIds([]);
                void saveMapping('retire', [], cutoverNotesRef.current);
              } else if (nextAct !== 'split') {
                const nextTargets =
                  targetIdsRef.current.length > 1
                    ? [targetIdsRef.current[0]]
                    : targetIdsRef.current;
                if (nextTargets !== targetIdsRef.current) {
                  targetIdsRef.current = nextTargets;
                  setTargetIds(nextTargets);
                }
                if (nextTargets.length > 0) {
                  void saveMapping(nextAct, nextTargets, cutoverNotesRef.current);
                }
              } else if (targetIdsRef.current.length > 0) {
                void saveMapping('split', targetIdsRef.current, cutoverNotesRef.current);
              }
            }}
            className="rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="move">Move (1→1)</option>
            <option value="split">Split (1→N)</option>
            <option value="merge">Merge (N→1)</option>
            <option value="retire">Retire</option>
          </select>

          {action === 'retire' ? (
            <div className="text-[11px] italic text-slate-500">
              Circuit will be decommissioned on cutover
            </div>
          ) : action === 'split' ? (
            <div className="flex flex-wrap gap-1.5">
              {targetChoices.length === 0 ? (
                <span className="text-[11px] text-slate-400">
                  Add breakers to target panel first
                </span>
              ) : (
                targetChoices.map((tb) => {
                  const checked = targetIds.includes(tb.id);
                  return (
                    <label
                      key={tb.id}
                      className={`inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] cursor-pointer ${
                        checked
                          ? 'border-amber-500 bg-amber-500/15 text-amber-400'
                          : 'border-slate-300 dark:border-slate-700'
                      }`}
                    >
                      <input
                        type="checkbox"
                        disabled={saving}
                        checked={checked}
                        onChange={(e) => {
                          const next = e.target.checked
                            ? [...targetIdsRef.current, tb.id]
                            : targetIdsRef.current.filter((id) => id !== tb.id);
                          targetIdsRef.current = next;
                          setTargetIds(next);
                          if (next.length > 0) {
                            void saveMapping('split', next, cutoverNotesRef.current);
                          }
                        }}
                      />
                      #{formatSlotSummary(tb.slots)} {tb.label || 'Unnamed'}
                    </label>
                  );
                })
              )}
            </div>
          ) : (
            <select
              value={targetIds[0] ?? ''}
              disabled={saving}
              onChange={(e) => {
                const tid = e.target.value;
                const next = tid ? [tid] : [];
                targetIdsRef.current = next;
                setTargetIds(next);
                if (tid) {
                  void saveMapping(actionRef.current, next, cutoverNotesRef.current);
                }
              }}
              className="rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
            >
              <option value="">— Pick Target Breaker —</option>
              {targetChoices.map((tb) => (
                <option key={tb.id} value={tb.id}>
                  #{formatSlotSummary(tb.slots)} · {tb.label || 'Unnamed'} (
                  {tb.amperage ?? '—'}A {tb.poles}P)
                </option>
              ))}
            </select>
          )}

          <div className="flex items-center gap-1">
            <button
              type="button"
              disabled={saving || !isRowDirty || (action !== 'retire' && targetIds.length === 0)}
              onClick={() => void saveMapping(action, targetIds, cutoverNotes)}
              className="rounded-lg bg-amber-500/20 px-2.5 py-1.5 text-[11px] font-semibold text-amber-500 hover:bg-amber-500/30 disabled:opacity-40"
            >
              Save
            </button>
            {isMapped && (
              <button
                type="button"
                disabled={saving}
                onClick={clearMapping}
                className="rounded-lg border border-slate-300 px-2 py-1.5 text-[11px] text-slate-400 hover:text-red-400 dark:border-slate-700"
              >
                Unmap
              </button>
            )}
          </div>
        </div>
      )}

      {!locked && (
        <input
          type="text"
          value={cutoverNotes}
          disabled={saving}
          onChange={(e) => {
            cutoverNotesRef.current = e.target.value;
            setCutoverNotes(e.target.value);
          }}
          onBlur={() => {
            if (
              cutoverNotesRef.current !== persistedNotes &&
              (actionRef.current === 'retire' || targetIdsRef.current.length > 0)
            ) {
              void saveMapping(
                actionRef.current,
                targetIdsRef.current,
                cutoverNotesRef.current
              );
            }
          }}
          onKeyDown={(e) => {
            if (
              e.key === 'Enter' &&
              cutoverNotesRef.current !== persistedNotes &&
              (actionRef.current === 'retire' || targetIdsRef.current.length > 0)
            ) {
              e.currentTarget.blur();
            }
          }}
          placeholder="Cutover note (e.g., Top entry short wire — land in upper 10 slots)"
          className="w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] dark:border-slate-800 dark:bg-slate-900"
        />
      )}
    </div>
  );
}

function CreateUpgradeModal({
  activePanels,
  onCreated,
  onClose,
}: {
  activePanels: PanelSummary[];
  onCreated: (created: UpgradeDetail) => void;
  onClose: () => void;
}) {
  const [name, setName] = useState('200A Panel Upgrade');
  const [sourcePanelId, setSourcePanelId] = useState(activePanels[0]?.id ?? '');
  const [targetName, setTargetName] = useState('New 200A Main Panel');
  const [targetRole, setTargetRole] = useState<PanelRole>('main_service');
  const [targetAmps, setTargetAmps] = useState('200');
  const [targetSlots, setTargetSlots] = useState('40');
  const [targetManufacturer, setTargetManufacturer] = useState('Square D QO');
  const [plugOnNeutral, setPlugOnNeutral] = useState(true);
  const [targetDate, setTargetDate] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setSaving(true);

    try {
      const created = await createUpgrade({
        name: name.trim(),
        source_panel_id: sourcePanelId,
        target_date: targetDate || null,
        electrician_notes: '',
        checklist_json: JSON.stringify({
          spd_230_67: true,
          ext_disconnect_230_85: targetRole === 'subpanel',
          grounding_rods: true,
          permit_pulled: false,
        }),
        target_panel: {
          name: targetName.trim(),
          location: '',
          panel_role: targetRole,
          bus_type: 'main_breaker',
          breaker_style: 'toggle',
          column_layout: 'odd_even',
          phase_layout: 'alternating_rows',
          plug_on_neutral: plugOnNeutral,
          total_slots: Number.parseInt(targetSlots, 10) || 40,
          split_upper_slots: null,
          main_amperage: Number.parseInt(targetAmps, 10) || 200,
          voltage: '120/240V',
          manufacturer: targetManufacturer.trim(),
          model_number: '',
          notes: '',
          sort_order: 0,
        },
      });
      onCreated(created);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to create upgrade plan.');
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs">
      <div className="w-full max-w-lg rounded-2xl border border-slate-200 bg-white p-6 shadow-2xl dark:border-slate-800 dark:bg-slate-900">
        <div className="mb-4 flex items-center justify-between gap-2.5">
          <div className="flex items-center gap-2.5">
            <Zap className="h-5 w-5 text-amber-500" />
            <h2 className="text-base font-semibold">Plan Panel Upgrade / Swap</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close"
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="space-y-3.5">
          <div>
            <label className="mb-1 block text-xs font-medium">Upgrade Plan Name</label>
            <input
              type="text"
              required
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>

          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs font-medium">Source Panel to Replace</label>
              <select
                value={sourcePanelId}
                onChange={(e) => setSourcePanelId(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
              >
                {activePanels.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.breaker_style}, {p.total_slots} spaces)
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="mb-1 block text-xs font-medium">Target Date (optional)</label>
              <input
                type="date"
                value={targetDate}
                onChange={(e) => setTargetDate(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>

          <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5 space-y-3 dark:border-slate-800 dark:bg-slate-950/60">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-500">
              Target Replacement Panel
            </div>
            <div className="grid gap-2.5 sm:grid-cols-2">
              <div>
                <label className="mb-1 block text-[11px] font-medium">Panel Name</label>
                <input
                  type="text"
                  required
                  value={targetName}
                  onChange={(e) => setTargetName(e.target.value)}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[11px] font-medium">Manufacturer / Series</label>
                <input
                  type="text"
                  value={targetManufacturer}
                  onChange={(e) => setTargetManufacturer(e.target.value)}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
            </div>

            <div className="grid gap-2.5 sm:grid-cols-3">
              <div>
                <label className="mb-1 block text-[11px] font-medium">Role (NEC 230.85)</label>
                <select
                  value={targetRole}
                  onChange={(e) => setTargetRole(e.target.value as PanelRole)}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                >
                  <option value="main_service">Main Service</option>
                  <option value="subpanel">Subpanel (Ext Disc)</option>
                </select>
              </div>
              <div>
                <label className="mb-1 block text-[11px] font-medium">Main Amps</label>
                <input
                  type="number"
                  value={targetAmps}
                  onChange={(e) => setTargetAmps(e.target.value)}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
              <div>
                <label className="mb-1 block text-[11px] font-medium">Spaces</label>
                <input
                  type="number"
                  step={2}
                  value={targetSlots}
                  onChange={(e) => setTargetSlots(e.target.value)}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                />
              </div>
            </div>

            <label className="flex items-center gap-2 text-xs cursor-pointer">
              <input
                type="checkbox"
                checked={plugOnNeutral}
                onChange={(e) => setPlugOnNeutral(e.target.checked)}
                className="h-4 w-4"
              />
              Plug-On Neutral (PoN) Bus Bar
            </label>
          </div>

          {error && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500">
              {error}
            </div>
          )}

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-slate-300 px-3.5 py-2 text-xs dark:border-slate-700"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={saving}
              className="rounded-lg bg-amber-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400"
            >
              {saving ? 'Creating...' : 'Create Upgrade Plan'}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
