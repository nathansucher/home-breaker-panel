import { useCallback, useEffect, useMemo, useState } from 'react';
import { Columns3, List, Plus } from 'lucide-react';
import { listProjects } from '../../api/projects';
import { ApiError } from '../../api/client';
import {
  PROJECT_CATEGORY_LABELS,
  PROJECT_STATUS_LABELS,
  ProjectStatus,
  ProjectSummary,
} from '../../types/project';
import { formatCurrencyCents } from '../../utils/format';
import { ProjectDetailView } from './ProjectDetailView';
import { ProjectEditorModal } from './ProjectEditorModal';

interface ProjectsViewProps {
  readOnly?: boolean;
  initialProjectId?: string | null;
  jumpNonce?: number | null;
  onJumpConsumed?: (nonce: number) => void;
  onOpenFloor?: (floorId: string, roomId?: string | null) => void;
  onOpenUpgrades?: () => void;
}

const BOARD_STATUSES: ProjectStatus[] = [
  'idea',
  'planning',
  'in_progress',
  'on_hold',
  'completed',
  'cancelled',
];

export function ProjectsView({
  readOnly = false,
  initialProjectId,
  jumpNonce,
  onJumpConsumed,
  onOpenFloor,
  onOpenUpgrades,
}: ProjectsViewProps) {
  const [projects, setProjects] = useState<ProjectSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [viewMode, setViewMode] = useState<'list' | 'board'>('list');
  const [statusFilter, setStatusFilter] = useState<string>('');
  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(null);
  const [showEditor, setShowEditor] = useState(false);

  const loadProjects = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const items = await listProjects();
      setProjects(items);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to load projects.');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadProjects();
  }, [loadProjects]);

  useEffect(() => {
    if (initialProjectId && jumpNonce != null) {
      setSelectedProjectId(initialProjectId);
      onJumpConsumed?.(jumpNonce);
    }
  }, [initialProjectId, jumpNonce, onJumpConsumed]);

  const filtered = useMemo(() => {
    if (!statusFilter) return projects;
    return projects.filter((p) => p.status === statusFilter);
  }, [projects, statusFilter]);

  const activeTotals = useMemo(() => {
    const active = projects.filter((p) =>
      ['planning', 'in_progress', 'on_hold'].includes(p.status)
    );
    return {
      count: active.length,
      budget: active.reduce((sum, p) => sum + (p.budget_cents ?? 0), 0),
      spent: active.reduce((sum, p) => sum + p.spent_cents, 0),
    };
  }, [projects]);

  if (selectedProjectId) {
    return (
      <ProjectDetailView
        key={selectedProjectId}
        projectId={selectedProjectId}
        readOnly={readOnly}
        onBack={() => {
          setSelectedProjectId(null);
          void loadProjects();
        }}
        onDeleted={() => {
          setSelectedProjectId(null);
          void loadProjects();
        }}
        onOpenFloor={onOpenFloor}
        onOpenUpgrades={onOpenUpgrades}
      />
    );
  }

  function renderProjectCard(project: ProjectSummary) {
    const pct =
      project.task_count > 0
        ? Math.round((project.completed_task_count / project.task_count) * 100)
        : 0;
    return (
      <button
        key={project.id}
        type="button"
        onClick={() => setSelectedProjectId(project.id)}
        className="w-full rounded-xl border border-slate-200 bg-white p-4 text-left transition hover:border-amber-500/50 dark:border-slate-800 dark:bg-slate-900 dark:hover:border-amber-500/40"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-sm font-semibold">{project.title}</span>
            <span className="rounded-full bg-slate-100 px-2 py-0.5 text-[10px] font-medium text-slate-700 dark:bg-slate-800 dark:text-slate-300">
              {PROJECT_CATEGORY_LABELS[project.category]}
            </span>
          </div>
          <span className="rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold text-amber-700 dark:text-amber-300">
            {PROJECT_STATUS_LABELS[project.status]}
          </span>
        </div>

        {(project.room_name || project.panel_upgrade_name) && (
          <p className="mt-1 text-[11px] text-slate-500 dark:text-slate-400">
            {[
              project.room_name ? `Room: ${project.room_name}` : null,
              project.panel_upgrade_name ? `Upgrade: ${project.panel_upgrade_name}` : null,
            ]
              .filter(Boolean)
              .join(' · ')}
          </p>
        )}

        <div className="mt-3 flex flex-wrap items-center justify-between gap-3 text-[11px] text-slate-500 dark:text-slate-400">
          <span>
            Tasks: {project.completed_task_count}/{project.task_count} ({pct}%)
          </span>
          <span>
            {formatCurrencyCents(project.spent_cents)}
            {project.budget_cents != null ? ` / ${formatCurrencyCents(project.budget_cents)}` : ''}
          </span>
        </div>
        {project.task_count > 0 && (
          <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-slate-100 dark:bg-slate-800">
            <div className="h-full bg-emerald-500" style={{ width: `${pct}%` }} />
          </div>
        )}
      </button>
    );
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight">Home Improvement Projects</h1>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            {activeTotals.count} active · {formatCurrencyCents(activeTotals.spent)} spent of{' '}
            {formatCurrencyCents(activeTotals.budget)} budgeted
          </p>
        </div>
        <div className="flex items-center gap-2">
          <div className="inline-flex rounded-lg border border-slate-300 bg-white p-0.5 dark:border-slate-700 dark:bg-slate-900">
            <button
              type="button"
              onClick={() => setViewMode('list')}
              className={`rounded-md p-1.5 ${
                viewMode === 'list'
                  ? 'bg-amber-500/20 text-amber-700 dark:text-amber-300'
                  : 'text-slate-500'
              }`}
              title="List view"
            >
              <List className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => setViewMode('board')}
              className={`rounded-md p-1.5 ${
                viewMode === 'board'
                  ? 'bg-amber-500/20 text-amber-700 dark:text-amber-300'
                  : 'text-slate-500'
              }`}
              title="Board view"
            >
              <Columns3 className="h-3.5 w-3.5" />
            </button>
          </div>
          {!readOnly && (
            <button
              type="button"
              onClick={() => setShowEditor(true)}
              className="inline-flex items-center gap-1.5 rounded-lg bg-amber-500 px-3.5 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400"
            >
              <Plus className="h-3.5 w-3.5" />
              New Project
            </button>
          )}
        </div>
      </div>

      {viewMode === 'list' && (
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => setStatusFilter('')}
            className={`rounded-full px-3 py-1 text-xs font-medium ${
              statusFilter === ''
                ? 'bg-amber-500/20 text-amber-700 ring-1 ring-amber-500/40 dark:text-amber-300'
                : 'border border-slate-200 bg-white text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400'
            }`}
          >
            All ({projects.length})
          </button>
          {BOARD_STATUSES.map((s) => (
            <button
              key={s}
              type="button"
              onClick={() => setStatusFilter(s)}
              className={`rounded-full px-3 py-1 text-xs font-medium ${
                statusFilter === s
                  ? 'bg-amber-500/20 text-amber-700 ring-1 ring-amber-500/40 dark:text-amber-300'
                  : 'border border-slate-200 bg-white text-slate-600 hover:bg-slate-100 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400'
              }`}
            >
              {PROJECT_STATUS_LABELS[s]}
            </button>
          ))}
        </div>
      )}

      {error && (
        <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500">
          {error}
        </div>
      )}

      {loading ? (
        <div className="rounded-2xl border border-slate-200 bg-white p-8 text-center text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900">
          Loading projects...
        </div>
      ) : projects.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-10 text-center dark:border-slate-700 dark:bg-slate-900/60">
          <p className="text-sm font-medium">No home improvement projects yet</p>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            Track remodels, permits, contractor bids, expenses, and in-wall photos.
          </p>
        </div>
      ) : viewMode === 'list' ? (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {filtered.map((p) => renderProjectCard(p))}
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-3 lg:grid-cols-6">
          {BOARD_STATUSES.map((status) => {
            const col = projects.filter((p) => p.status === status);
            return (
              <div
                key={status}
                className="space-y-2 rounded-xl border border-slate-200 bg-slate-100/70 p-2.5 dark:border-slate-800 dark:bg-slate-900/50"
              >
                <div className="flex items-center justify-between px-1 text-xs font-semibold">
                  <span>{PROJECT_STATUS_LABELS[status]}</span>
                  <span className="text-slate-500">{col.length}</span>
                </div>
                {col.map((p) => renderProjectCard(p))}
              </div>
            );
          })}
        </div>
      )}

      {showEditor && (
        <ProjectEditorModal
          project={null}
          onSaved={(created) => {
            setShowEditor(false);
            setProjects((prev) => [created, ...prev]);
            setSelectedProjectId(created.id);
          }}
          onClose={() => setShowEditor(false)}
        />
      )}
    </div>
  );
}
