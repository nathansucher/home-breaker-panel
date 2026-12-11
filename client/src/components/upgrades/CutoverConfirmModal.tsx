import { useEffect, useState } from 'react';
import { AlertTriangle, CheckCircle2, RotateCcw, X } from 'lucide-react';
import {
  executeCutover,
  getCutoverPreview,
  revertCutover,
} from '../../api/upgrades';
import { ApiError } from '../../api/client';
import { CutoverPreview, UpgradeDetail } from '../../types/upgrade';

interface CutoverConfirmModalProps {
  upgrade: UpgradeDetail;
  mode: 'cutover' | 'revert';
  onCompleted: (updated: UpgradeDetail) => void;
  onClose: () => void;
}

export function CutoverConfirmModal({
  upgrade,
  mode,
  onCompleted,
  onClose,
}: CutoverConfirmModalProps) {
  const [preview, setPreview] = useState<CutoverPreview | null>(null);
  const [loading, setLoading] = useState(mode === 'cutover');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [retryNonce, setRetryNonce] = useState(0);

  useEffect(() => {
    if (mode !== 'cutover') {
      setLoading(false);
      setPreview(null);
      setError(null);
      return;
    }

    let cancelled = false;
    setLoading(true);
    setPreview(null);
    setError(null);

    getCutoverPreview(upgrade.id)
      .then((res) => {
        if (!cancelled) setPreview(res);
      })
      .catch((err) => {
        if (!cancelled) {
          setError(
            err instanceof ApiError ? err.message : 'Failed to load cutover preview.'
          );
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [upgrade.id, mode, retryNonce]);

  async function handleConfirm() {
    setBusy(true);
    setError(null);
    try {
      const updated =
        mode === 'cutover'
          ? await executeCutover(upgrade.id)
          : await revertCutover(upgrade.id);
      onCompleted(updated);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Operation failed.');
      setBusy(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs">
      <div className="max-h-[90vh] w-full max-w-xl overflow-y-auto rounded-2xl border border-slate-200 bg-white p-6 shadow-2xl dark:border-slate-800 dark:bg-slate-900">
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-base font-semibold">
            {mode === 'cutover'
              ? `Execute Panel Cutover: ${upgrade.name}`
              : `Revert Panel Cutover: ${upgrade.name}`}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close"
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {mode === 'revert' ? (
          <div className="space-y-4">
            <div className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-3.5 text-xs text-amber-800 dark:text-amber-200">
              <div className="flex items-center gap-1.5 font-semibold mb-1">
                <RotateCcw className="h-4 w-4" />
                Restore Pre-Cutover State
              </div>
              <p>
                Reverting will reactivate <strong>{upgrade.source_panel.name}</strong>, return{' '}
                <strong>{upgrade.target_panel.name}</strong> to <em>planned</em> draft status, and restore all fixture links, panel pins, subpanel feeders, and sibling drafts from the saved snapshot.
              </p>
            </div>
          </div>
        ) : loading ? (
          <p className="py-6 text-center text-xs text-slate-400">
            Running dry-run validation...
          </p>
        ) : preview ? (
          <div className="space-y-4">
            {preview.blocking_errors.length > 0 && (
              <div className="rounded-xl border border-red-500/40 bg-red-500/10 p-3.5 text-xs text-red-500 dark:text-red-300 space-y-1">
                <div className="flex items-center gap-1.5 font-semibold">
                  <AlertTriangle className="h-4 w-4" />
                  Cutover Blocked ({preview.blocking_errors.length})
                </div>
                {preview.blocking_errors.map((errMsg, i) => (
                  <div key={i}>• {errMsg}</div>
                ))}
              </div>
            )}

            {preview.warnings.length > 0 && (
              <div className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-3.5 text-xs text-amber-700 dark:text-amber-300 space-y-1">
                <div className="font-semibold">
                  Swap Warnings ({preview.warnings.length})
                </div>
                {preview.warnings.map((w, i) => (
                  <div key={i}>• {w.message}</div>
                ))}
              </div>
            )}

            <div className="rounded-xl border border-slate-200 bg-slate-50 p-4 text-xs space-y-1.5 dark:border-slate-800 dark:bg-slate-950/60">
              <div className="flex items-center gap-1.5 font-semibold text-emerald-600 dark:text-emerald-400 mb-1">
                <CheckCircle2 className="h-4 w-4" />
                Dry-Run Impact Summary
              </div>
              <div>
                • Promote <strong>{upgrade.target_panel.name}</strong> → Active; archive{' '}
                <strong>{upgrade.source_panel.name}</strong> (read-only history)
              </div>
              <div>
                • Remap <strong>{preview.impact.fixtures_remapped}</strong> floor-plan fixtures (
                <strong>{preview.impact.fixtures_unassigned}</strong> retired/unassigned)
              </div>
              <div>
                • Update <strong>{preview.impact.panel_pins_remapped}</strong> panel location pins &amp;{' '}
                <strong>{preview.impact.upstream_feeders_remapped}</strong> upstream feeders
              </div>
              <div>
                • Transfer <strong>{preview.impact.downstream_subpanels_transferred}</strong> downstream subpanel links
              </div>
              {preview.impact.sibling_drafts_cancelled > 0 && (
                <div>
                  • Cancel <strong>{preview.impact.sibling_drafts_cancelled}</strong> competing draft upgrade(s)
                </div>
              )}
            </div>
          </div>
        ) : null}

        {error && (
          <div className="mt-3 flex items-center justify-between gap-3 rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500">
            <span>{error}</span>
            {mode === 'cutover' && !loading && !preview && (
              <button
                type="button"
                onClick={() => setRetryNonce((n) => n + 1)}
                className="shrink-0 rounded-md border border-red-500/40 bg-red-500/15 px-2.5 py-1 text-[11px] font-semibold text-red-600 hover:bg-red-500/25 dark:text-red-300"
              >
                Retry
              </button>
            )}
          </div>
        )}

        <div className="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-slate-300 px-4 py-2 text-xs font-medium dark:border-slate-700"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={busy || (mode === 'cutover' && (!preview || !preview.can_cutover))}
            onClick={handleConfirm}
            className={`rounded-lg px-4 py-2 text-xs font-semibold disabled:opacity-50 ${
              mode === 'cutover'
                ? 'bg-emerald-500 text-slate-950 hover:bg-emerald-400'
                : 'bg-amber-500 text-slate-950 hover:bg-amber-400'
            }`}
          >
            {busy
              ? 'Processing...'
              : mode === 'cutover'
                ? 'Execute Cutover'
                : 'Revert Cutover'}
          </button>
        </div>
      </div>
    </div>
  );
}
