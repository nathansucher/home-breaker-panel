import { useEffect, useId, useState } from 'react';
import { Sparkles, X } from 'lucide-react';
import { createMaintenanceTask, listMaintenanceTemplates } from '../../api/maintenance';
import { ApiError } from '../../api/client';
import { MAINTENANCE_CATEGORY_LABELS, MaintenanceTemplate } from '../../types/maintenance';
import { formatIntervalLabel, todayIsoDate } from '../../utils/format';
import { Modal } from '../ui/Modal';

interface TemplatePickerModalProps {
  existingTitles: string[];
  onAdded: (count: number) => void;
  onClose: () => void;
}

export function TemplatePickerModal({
  existingTitles,
  onAdded,
  onClose,
}: TemplatePickerModalProps) {
  const titleId = useId();
  const [templates, setTemplates] = useState<MaintenanceTemplate[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [addedTotal, setAddedTotal] = useState(0);
  const [error, setError] = useState<string | null>(null);

  function handleDismiss() {
    if (addedTotal > 0) {
      onAdded(addedTotal);
    } else {
      onClose();
    }
  }

  const normalizedExisting = new Set(existingTitles.map((t) => t.trim().toLowerCase()));

  useEffect(() => {
    listMaintenanceTemplates()
      .then((items) => setTemplates(items))
      .catch(() => setError('Failed to load starter templates.'))
      .finally(() => setLoading(false));
  }, []);

  function toggle(key: string) {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  async function handleAddSelected() {
    const picks = templates.filter((t) => selected.has(t.key));
    if (picks.length === 0) return;
    setSaving(true);
    setError(null);
    const today = todayIsoDate();

    let createdHere = 0;
    try {
      for (const tpl of picks) {
        await createMaintenanceTask({
          title: tpl.title,
          description: tpl.description,
          category: tpl.category,
          priority: tpl.priority,
          status: 'active',
          schedule_type: tpl.schedule_type,
          interval_value: tpl.interval_value,
          interval_unit: tpl.interval_unit,
          anchor_mode: 'completion',
          next_due_date: today,
          estimated_minutes: tpl.estimated_minutes,
          estimated_cost_cents: null,
          consumables_notes: tpl.consumables_notes,
          floor_id: null,
          room_id: null,
          fixture_id: null,
          panel_id: null,
        });
        createdHere++;
        setSelected((prev) => {
          const next = new Set(prev);
          next.delete(tpl.key);
          return next;
        });
      }
      onAdded(addedTotal + createdHere);
    } catch (err) {
      if (createdHere > 0) {
        setAddedTotal((prev) => prev + createdHere);
      }
      setError(err instanceof ApiError ? err.message : 'Failed to add selected templates.');
    } finally {
      setSaving(false);
    }
  }

  return (
    <Modal titleId={titleId} onClose={handleDismiss} preventClose={saving} maxWidthClass="max-w-2xl">
      <div className="mb-4 flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Sparkles className="h-5 w-5 text-amber-500" />
          <h2 id={titleId} className="text-base font-semibold">
            Starter Maintenance Templates
          </h2>
        </div>
        <button
          type="button"
          onClick={handleDismiss}
          disabled={saving}
          aria-label="Close"
          className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      {loading ? (
        <p className="py-8 text-center text-xs text-slate-500">Loading templates...</p>
      ) : (
        <div className="max-h-[55vh] space-y-2 overflow-y-auto pr-1">
          {templates.map((tpl) => {
            const exists = normalizedExisting.has(tpl.title.toLowerCase());
            const checked = selected.has(tpl.key);
            return (
              <label
                key={tpl.key}
                className={`flex cursor-pointer items-start gap-3 rounded-xl border p-3 text-xs transition ${
                  checked
                    ? 'border-amber-500/60 bg-amber-500/10'
                    : 'border-slate-200 hover:bg-slate-50 dark:border-slate-800 dark:hover:bg-slate-800/50'
                }`}
              >
                <input
                  type="checkbox"
                  checked={checked}
                  onChange={() => toggle(tpl.key)}
                  className="mt-0.5 h-4 w-4 rounded border-slate-400 text-amber-500 focus:ring-amber-500"
                />
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-semibold text-slate-900 dark:text-slate-100">
                      {tpl.title}
                    </span>
                    <span className="rounded-full bg-slate-200 px-2 py-0.5 text-[10px] font-medium text-slate-700 dark:bg-slate-800 dark:text-slate-300">
                      {MAINTENANCE_CATEGORY_LABELS[tpl.category]}
                    </span>
                    <span className="text-[11px] text-slate-500 dark:text-slate-400">
                      {formatIntervalLabel(
                        tpl.schedule_type,
                        tpl.interval_value,
                        tpl.interval_unit
                      )}
                    </span>
                    {exists && (
                      <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-700 dark:text-emerald-400">
                        Already added
                      </span>
                    )}
                  </div>
                  <p className="mt-1 text-slate-600 dark:text-slate-400">{tpl.description}</p>
                </div>
              </label>
            );
          })}
        </div>
      )}

      {error && (
        <div className="mt-3 rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500">
          {error}
        </div>
      )}

      <div className="mt-4 flex items-center justify-between gap-2">
        <span className="text-xs text-slate-500 dark:text-slate-400">
          {selected.size} selected (due dates default to today so you can adjust)
        </span>
        <div className="flex gap-2">
          <button
            type="button"
            disabled={saving}
            onClick={handleDismiss}
            className="rounded-lg border border-slate-300 px-3.5 py-2 text-xs font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
          >
            {addedTotal > 0 ? 'Done' : 'Cancel'}
          </button>
          <button
            type="button"
            disabled={saving || selected.size === 0}
            onClick={handleAddSelected}
            className="rounded-lg bg-amber-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-50"
          >
            {saving ? 'Adding...' : `Add ${selected.size} Task${selected.size === 1 ? '' : 's'}`}
          </button>
        </div>
      </div>
    </Modal>
  );
}
