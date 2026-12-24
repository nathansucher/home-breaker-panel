import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Box,
  Calendar,
  CheckCircle2,
  Clock,
  Cpu,
  Edit2,
  Layers,
  Plus,
  Search,
  Sparkles,
  Trash2,
} from 'lucide-react';
import {
  deleteMaintenanceLog,
  deleteMaintenanceTask,
  downloadMaintenanceCalendar,
  getMaintenanceTask,
  listMaintenanceTasks,
} from '../../api/maintenance';
import { ApiError } from '../../api/client';
import {
  MAINTENANCE_CATEGORY_LABELS,
  MaintenanceCategory,
  MaintenanceLog,
  MaintenanceTask,
} from '../../types/maintenance';
import {
  formatCurrencyCents,
  formatDueBadge,
  formatIntervalLabel,
  todayIsoDate,
} from '../../utils/format';
import { CompleteTaskModal } from './CompleteTaskModal';
import { MaintenanceTaskModal } from './MaintenanceTaskModal';
import { TemplatePickerModal } from './TemplatePickerModal';

type FilterTab = 'all' | 'overdue' | 'soon' | 'upcoming' | 'paused';

interface MaintenanceViewProps {
  readOnly?: boolean;
  initialTaskId?: string | null;
  jumpNonce?: number | null;
  onJumpConsumed?: (nonce: number) => void;
  onOpenPanel?: (panelId: string) => void;
  onOpenFloor?: (floorId: string, roomId?: string | null) => void;
  onOpenAsset?: (assetId: string) => void;
}

const CATEGORIES = Object.keys(MAINTENANCE_CATEGORY_LABELS) as MaintenanceCategory[];

export function MaintenanceView({
  readOnly = false,
  initialTaskId,
  jumpNonce,
  onJumpConsumed,
  onOpenPanel,
  onOpenFloor,
  onOpenAsset,
}: MaintenanceViewProps) {
  const [tasks, setTasks] = useState<MaintenanceTask[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [filterTab, setFilterTab] = useState<FilterTab>('all');
  const [categoryFilter, setCategoryFilter] = useState<string>('');
  const [searchQuery, setSearchQuery] = useState('');

  const [selectedTaskId, setSelectedTaskId] = useState<string | null>(null);
  const [selectedLogs, setSelectedLogs] = useState<MaintenanceLog[]>([]);
  const [logsLoading, setLogsLoading] = useState(false);

  const [showEditor, setShowEditor] = useState(false);
  const [editingTask, setEditingTask] = useState<MaintenanceTask | null>(null);
  const [completingTask, setCompletingTask] = useState<MaintenanceTask | null>(null);
  const [showTemplates, setShowTemplates] = useState(false);

  const today = todayIsoDate();

  const loadTasks = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const items = await listMaintenanceTasks();
      setTasks(items);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to load maintenance tasks.');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadTasks();
  }, [loadTasks]);

  useEffect(() => {
    if (initialTaskId && jumpNonce != null) {
      setSelectedTaskId(initialTaskId);
      onJumpConsumed?.(jumpNonce);
    }
  }, [initialTaskId, jumpNonce, onJumpConsumed]);

  const loadLogs = useCallback(async (taskId: string) => {
    setLogsLoading(true);
    try {
      const detail = await getMaintenanceTask(taskId);
      setSelectedLogs(detail.logs);
    } catch {
      setSelectedLogs([]);
    } finally {
      setLogsLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!selectedTaskId) {
      setSelectedLogs([]);
      return;
    }
    let cancelled = false;
    setLogsLoading(true);
    getMaintenanceTask(selectedTaskId)
      .then((detail) => {
        if (!cancelled) setSelectedLogs(detail.logs);
      })
      .catch(() => {
        if (!cancelled) setSelectedLogs([]);
      })
      .finally(() => {
        if (!cancelled) setLogsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedTaskId]);

  const selectedTask = useMemo(
    () => tasks.find((t) => t.id === selectedTaskId) ?? null,
    [tasks, selectedTaskId]
  );

  const filteredTasks = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return tasks.filter((t) => {
      if (categoryFilter && t.category !== categoryFilter) return false;
      if (
        q &&
        !t.title.toLowerCase().includes(q) &&
        !t.description.toLowerCase().includes(q) &&
        !t.consumables_notes.toLowerCase().includes(q)
      ) {
        return false;
      }
      const badge = formatDueBadge(t.next_due_date, t.status, today);
      if (filterTab === 'overdue') return badge.tone === 'overdue';
      if (filterTab === 'soon') return badge.tone === 'soon';
      if (filterTab === 'upcoming') return t.status === 'active' && badge.tone === 'ok';
      if (filterTab === 'paused') return t.status !== 'active';
      return true;
    });
  }, [tasks, filterTab, categoryFilter, searchQuery, today]);

  const counts = useMemo(() => {
    let overdue = 0;
    let soon = 0;
    for (const t of tasks) {
      const b = formatDueBadge(t.next_due_date, t.status, today);
      if (b.tone === 'overdue') overdue++;
      else if (b.tone === 'soon') soon++;
    }
    return { overdue, soon };
  }, [tasks, today]);

  async function handleDeleteTask(task: MaintenanceTask) {
    if (!window.confirm(`Delete maintenance task "${task.title}" and its completion history?`)) {
      return;
    }
    try {
      await deleteMaintenanceTask(task.id);
      setTasks((prev) => prev.filter((t) => t.id !== task.id));
      if (selectedTaskId === task.id) setSelectedTaskId(null);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to delete task.');
    }
  }

  async function handleDeleteLog(logId: string) {
    if (!selectedTask) return;
    try {
      await deleteMaintenanceLog(logId);
      setSelectedLogs((prev) => prev.filter((l) => l.id !== logId));
      setTasks((prev) =>
        prev.map((t) =>
          t.id === selectedTask.id ? { ...t, log_count: Math.max(0, t.log_count - 1) } : t
        )
      );
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to delete log.');
    }
  }

  async function handleExportIcs() {
    try {
      await downloadMaintenanceCalendar();
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Calendar export failed.');
    }
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight">Scheduled Maintenance</h1>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Track recurring upkeep, consumables, and completion history across the house.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {!readOnly && (
            <button
              type="button"
              onClick={() => setShowTemplates(true)}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs font-medium hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <Sparkles className="h-3.5 w-3.5 text-amber-500" />
              Starter Templates
            </button>
          )}
          <button
            type="button"
            onClick={handleExportIcs}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-3 py-2 text-xs font-medium hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <Calendar className="h-3.5 w-3.5" />
            Export .ics
          </button>
          {!readOnly && (
            <button
              type="button"
              onClick={() => {
                setEditingTask(null);
                setShowEditor(true);
              }}
              className="inline-flex items-center gap-1.5 rounded-lg bg-amber-500 px-3.5 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400"
            >
              <Plus className="h-3.5 w-3.5" />
              New Task
            </button>
          )}
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        {(
          [
            ['all', `All (${tasks.length})`],
            ['overdue', `Overdue (${counts.overdue})`],
            ['soon', `Due Soon (${counts.soon})`],
            ['upcoming', 'Upcoming'],
            ['paused', 'Paused / Archived'],
          ] as [FilterTab, string][]
        ).map(([key, label]) => (
          <button
            key={key}
            type="button"
            onClick={() => setFilterTab(key)}
            className={`rounded-full px-3 py-1 text-xs font-medium transition ${
              filterTab === key
                ? 'bg-amber-500/20 text-amber-700 ring-1 ring-amber-500/40 dark:text-amber-300'
                : 'border border-slate-200 bg-white text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400 dark:hover:bg-slate-800'
            }`}
          >
            {label}
          </button>
        ))}

        <div className="ml-auto flex flex-wrap items-center gap-2">
          <select
            value={categoryFilter}
            onChange={(e) => setCategoryFilter(e.target.value)}
            className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs outline-none focus:border-amber-500 dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="">All Categories</option>
            {CATEGORIES.map((c) => (
              <option key={c} value={c}>
                {MAINTENANCE_CATEGORY_LABELS[c]}
              </option>
            ))}
          </select>
          <div className="relative">
            <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-400" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Filter tasks..."
              className="w-44 rounded-lg border border-slate-300 bg-white py-1.5 pl-8 pr-2.5 text-xs outline-none focus:border-amber-500 dark:border-slate-700 dark:bg-slate-900"
            />
          </div>
        </div>
      </div>

      {error && (
        <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500">
          {error}
        </div>
      )}

      <div className="grid grid-cols-1 gap-5 lg:grid-cols-3">
        <div className="lg:col-span-2 space-y-2.5">
          {loading ? (
            <div className="rounded-2xl border border-slate-200 bg-white p-8 text-center text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900">
              Loading maintenance schedule...
            </div>
          ) : filteredTasks.length === 0 ? (
            <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-10 text-center dark:border-slate-700 dark:bg-slate-900/60">
              <p className="text-sm font-medium">No maintenance tasks match</p>
              <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
                Add a task manually or load common residential tasks from Starter Templates.
              </p>
            </div>
          ) : (
            filteredTasks.map((task) => {
              const badge = formatDueBadge(task.next_due_date, task.status, today);
              const isSelected = selectedTaskId === task.id;
              return (
                <div
                  key={task.id}
                  onClick={() => setSelectedTaskId(task.id)}
                  className={`cursor-pointer rounded-xl border bg-white p-4 transition dark:bg-slate-900 ${
                    isSelected
                      ? 'border-amber-500/60 ring-1 ring-amber-500/30'
                      : 'border-slate-200 hover:border-slate-300 dark:border-slate-800 dark:hover:border-slate-700'
                  }`}
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-sm font-semibold">{task.title}</h3>
                        <span className="rounded-full bg-slate-100 px-2 py-0.5 text-[10px] font-medium text-slate-700 dark:bg-slate-800 dark:text-slate-300">
                          {MAINTENANCE_CATEGORY_LABELS[task.category]}
                        </span>
                        {badge.tone === 'overdue' && (
                          <span className="rounded-full bg-red-500/15 px-2 py-0.5 text-[10px] font-semibold text-red-600 dark:text-red-400">
                            {badge.label}
                          </span>
                        )}
                        {badge.tone === 'soon' && (
                          <span className="rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold text-amber-700 dark:text-amber-400">
                            {badge.label}
                          </span>
                        )}
                        {badge.tone === 'ok' && (
                          <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-700 dark:text-emerald-400">
                            {badge.label}
                          </span>
                        )}
                        {task.status !== 'active' && (
                          <span className="rounded-full bg-slate-200 px-2 py-0.5 text-[10px] font-medium capitalize text-slate-600 dark:bg-slate-800 dark:text-slate-400">
                            {task.status}
                          </span>
                        )}
                      </div>
                      <div className="mt-1.5 flex flex-wrap items-center gap-3 text-[11px] text-slate-500 dark:text-slate-400">
                        <span className="inline-flex items-center gap-1">
                          <Clock className="h-3 w-3" />
                          {formatIntervalLabel(
                            task.schedule_type,
                            task.interval_value,
                            task.interval_unit
                          )}
                        </span>
                        {task.room_name && <span>Room: {task.room_name}</span>}
                        {task.panel_name && <span>Panel: {task.panel_name}</span>}
                        <span>{task.log_count} logged</span>
                      </div>
                    </div>

                    {!readOnly && (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          setCompletingTask(task);
                        }}
                        className="inline-flex shrink-0 items-center gap-1 rounded-lg bg-emerald-600/15 px-2.5 py-1.5 text-xs font-semibold text-emerald-700 hover:bg-emerald-600/25 dark:text-emerald-400"
                      >
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        Complete
                      </button>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>

        <aside className="rounded-2xl border border-slate-200 bg-white p-4 dark:border-slate-800 dark:bg-slate-900">
          {!selectedTask ? (
            <p className="py-10 text-center text-xs text-slate-500 dark:text-slate-400">
              Select a task to view details, supplies, spatial links, and completion history.
            </p>
          ) : (
            <div className="space-y-4 text-xs">
              <div className="flex items-start justify-between gap-2">
                <div>
                  <h2 className="text-sm font-semibold">{selectedTask.title}</h2>
                  <p className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                    {formatIntervalLabel(
                      selectedTask.schedule_type,
                      selectedTask.interval_value,
                      selectedTask.interval_unit
                    )}
                    {selectedTask.next_due_date ? ` · Next due ${selectedTask.next_due_date}` : ''}
                  </p>
                </div>
                {!readOnly && (
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => {
                        setEditingTask(selectedTask);
                        setShowEditor(true);
                      }}
                      title="Edit task"
                      className="rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
                    >
                      <Edit2 className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => handleDeleteTask(selectedTask)}
                      title="Delete task"
                      className="rounded-lg p-1.5 text-red-500 hover:bg-red-500/10"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                )}
              </div>

              {selectedTask.description && (
                <p className="whitespace-pre-wrap text-slate-700 dark:text-slate-300">
                  {selectedTask.description}
                </p>
              )}

              {selectedTask.consumables_notes && (
                <div className="rounded-lg border border-slate-200 bg-slate-50 p-2.5 dark:border-slate-800 dark:bg-slate-950/60">
                  <div className="mb-0.5 text-[10px] font-semibold uppercase tracking-wide text-slate-500">
                    Supplies / Consumables
                  </div>
                  <div>{selectedTask.consumables_notes}</div>
                </div>
              )}

              <div className="grid grid-cols-2 gap-2 text-[11px]">
                <div className="rounded-lg bg-slate-50 p-2 dark:bg-slate-950/60">
                  <div className="text-slate-500">Est. Time</div>
                  <div className="font-semibold">
                    {selectedTask.estimated_minutes != null
                      ? `${selectedTask.estimated_minutes} min`
                      : '—'}
                  </div>
                </div>
                <div className="rounded-lg bg-slate-50 p-2 dark:bg-slate-950/60">
                  <div className="text-slate-500">Est. Cost</div>
                  <div className="font-semibold">
                    {formatCurrencyCents(selectedTask.estimated_cost_cents)}
                  </div>
                </div>
              </div>

              {(selectedTask.floor_id || selectedTask.panel_id || selectedTask.asset_id) && (
                <div className="flex flex-wrap gap-2">
                  {selectedTask.asset_id && (
                    <button
                      type="button"
                      onClick={() => onOpenAsset?.(selectedTask.asset_id!)}
                      className="inline-flex items-center gap-1 rounded-lg border border-slate-300 px-2.5 py-1 text-[11px] font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
                    >
                      <Box className="h-3 w-3 text-sky-500" />
                      {selectedTask.asset_name ?? 'View Asset'}
                    </button>
                  )}
                  {selectedTask.floor_id && (
                    <button
                      type="button"
                      onClick={() => onOpenFloor?.(selectedTask.floor_id!, selectedTask.room_id)}
                      className="inline-flex items-center gap-1 rounded-lg border border-slate-300 px-2.5 py-1 text-[11px] font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
                    >
                      <Layers className="h-3 w-3 text-emerald-500" />
                      {selectedTask.room_name ?? selectedTask.floor_name ?? 'View Floor'}
                    </button>
                  )}
                  {selectedTask.panel_id && (
                    <button
                      type="button"
                      onClick={() => onOpenPanel?.(selectedTask.panel_id!)}
                      className="inline-flex items-center gap-1 rounded-lg border border-slate-300 px-2.5 py-1 text-[11px] font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
                    >
                      <Cpu className="h-3 w-3 text-amber-500" />
                      {selectedTask.panel_name ?? 'View Panel'}
                    </button>
                  )}
                </div>
              )}

              <div className="border-t border-slate-200 pt-3 dark:border-slate-800">
                <div className="mb-2 flex items-center justify-between">
                  <span className="font-semibold">Completion History</span>
                  {!readOnly && (
                    <button
                      type="button"
                      onClick={() => setCompletingTask(selectedTask)}
                      className="text-[11px] font-semibold text-emerald-600 hover:underline dark:text-emerald-400"
                    >
                      + Log Now
                    </button>
                  )}
                </div>

                {logsLoading ? (
                  <p className="text-slate-500">Loading history...</p>
                ) : selectedLogs.length === 0 ? (
                  <p className="text-slate-500 dark:text-slate-400">No completions logged yet.</p>
                ) : (
                  <div className="space-y-2">
                    {selectedLogs.map((log) => (
                      <div
                        key={log.id}
                        className="rounded-lg border border-slate-200 bg-slate-50 p-2.5 dark:border-slate-800 dark:bg-slate-950/60"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span className="font-medium">
                            {log.completed_at.slice(0, 10)}
                            {log.performed_by ? ` · ${log.performed_by}` : ''}
                          </span>
                          {!readOnly && (
                            <button
                              type="button"
                              onClick={() => handleDeleteLog(log.id)}
                              title="Delete log"
                              className="text-slate-400 hover:text-red-500"
                            >
                            <Trash2 className="h-3 w-3" />
                            </button>
                          )}
                        </div>
                        {(log.actual_cost_cents != null || log.duration_minutes != null) && (
                          <div className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                            {log.actual_cost_cents != null
                              ? formatCurrencyCents(log.actual_cost_cents)
                              : ''}
                            {log.actual_cost_cents != null && log.duration_minutes != null
                              ? ' · '
                              : ''}
                            {log.duration_minutes != null ? `${log.duration_minutes} min` : ''}
                          </div>
                        )}
                        {log.notes && (
                          <p className="mt-1 whitespace-pre-wrap text-slate-700 dark:text-slate-300">
                            {log.notes}
                          </p>
                        )}
                        {log.photo_path && (
                          <a
                            href={`/api/uploads/${encodeURIComponent(log.photo_path)}`}
                            target="_blank"
                            rel="noreferrer"
                            className="mt-2 block overflow-hidden rounded-lg border border-slate-200 dark:border-slate-700"
                          >
                            <img
                              src={`/api/uploads/${encodeURIComponent(log.photo_path)}`}
                              alt="Maintenance completion proof"
                              className="max-h-36 w-full object-cover"
                            />
                          </a>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}
        </aside>
      </div>

      {showEditor && (
        <MaintenanceTaskModal
          task={editingTask}
          onSaved={(saved) => {
            setShowEditor(false);
            setEditingTask(null);
            setTasks((prev) => {
              const idx = prev.findIndex((t) => t.id === saved.id);
              if (idx >= 0) {
                const next = [...prev];
                next[idx] = saved;
                return next;
              }
              return [saved, ...prev];
            });
            setSelectedTaskId(saved.id);
          }}
          onClose={() => {
            setShowEditor(false);
            setEditingTask(null);
          }}
        />
      )}

      {completingTask && (
        <CompleteTaskModal
          task={completingTask}
          onCompleted={(updated) => {
            setCompletingTask(null);
            setTasks((prev) => prev.map((t) => (t.id === updated.id ? updated : t)));
            if (selectedTaskId === updated.id) {
              void loadLogs(updated.id);
            }
          }}
          onClose={() => setCompletingTask(null)}
        />
      )}

      {showTemplates && (
        <TemplatePickerModal
          existingTitles={tasks.map((t) => t.title)}
          onAdded={() => {
            setShowTemplates(false);
            void loadTasks();
          }}
          onClose={() => setShowTemplates(false)}
        />
      )}
    </div>
  );
}
