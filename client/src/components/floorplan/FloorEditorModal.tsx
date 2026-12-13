import { FormEvent, useId, useState } from 'react';
import { Trash2, Upload, X } from 'lucide-react';
import {
  createFloor,
  deleteFloor,
  deleteFloorBackground,
  updateFloor,
  uploadFloorBackground,
} from '../../api/floors';
import { ApiError } from '../../api/client';
import { FloorDetail, UpsertFloorInput } from '../../types/floor';
import { Modal } from '../ui/Modal';

interface FloorEditorModalProps {
  floor: FloorDetail | null;
  onSaved: (floor: FloorDetail) => void;
  onBackgroundChanged?: (floor: FloorDetail) => void;
  onDeleted: (floorId: string) => void;
  onClose: () => void;
}

export function FloorEditorModal({
  floor,
  onSaved,
  onBackgroundChanged,
  onDeleted,
  onClose,
}: FloorEditorModalProps) {
  const isEdit = floor !== null;
  const baseId = useId();
  const titleId = `${baseId}-title`;

  const [name, setName] = useState(floor?.name ?? '1st Floor');
  const [levelOrder, setLevelOrder] = useState(String(floor?.level_order ?? 0));
  const [canvasWidth, setCanvasWidth] = useState(String(floor?.canvas_width ?? 1200));
  const [canvasHeight, setCanvasHeight] = useState(String(floor?.canvas_height ?? 800));
  const [opacity, setOpacity] = useState(floor?.background_opacity ?? 0.35);
  const [backgroundImage, setBackgroundImage] = useState<string | null>(
    floor?.background_image ?? null
  );

  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [uploadingBg, setUploadingBg] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const isBusy = saving || uploadingBg;

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);

    const payload: UpsertFloorInput = {
      name: name.trim(),
      level_order: Number.parseInt(levelOrder, 10) || 0,
      canvas_width: Number.parseInt(canvasWidth, 10) || 1200,
      canvas_height: Number.parseInt(canvasHeight, 10) || 800,
      background_opacity: opacity,
    };

    setSaving(true);
    try {
      const saved = isEdit
        ? await updateFloor(floor.id, payload)
        : await createFloor(payload);
      onSaved(saved);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to save floor.');
    } finally {
      setSaving(false);
    }
  }

  async function handleBgUpload(file: File | undefined) {
    if (!floor || !file) return;
    setUploadingBg(true);
    setError(null);
    try {
      const updated = await uploadFloorBackground(floor.id, file);
      setBackgroundImage(updated.background_image);
      onBackgroundChanged?.(updated);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to upload floor plan image.');
    } finally {
      setUploadingBg(false);
    }
  }

  async function handleBgDelete() {
    if (!floor) return;
    setUploadingBg(true);
    setError(null);
    try {
      const updated = await deleteFloorBackground(floor.id);
      setBackgroundImage(updated.background_image);
      onBackgroundChanged?.(updated);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to remove background image.');
    } finally {
      setUploadingBg(false);
    }
  }

  async function handleDelete() {
    if (!floor) return;
    setSaving(true);
    try {
      await deleteFloor(floor.id);
      onDeleted(floor.id);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to delete floor.');
      setSaving(false);
    }
  }

  return (
    <Modal
      titleId={titleId}
      onClose={onClose}
      preventClose={isBusy}
      maxWidthClass="max-w-lg"
    >
      <div className="mb-4 flex items-center justify-between">
        <h2 id={titleId} className="text-lg font-semibold">
          {isEdit ? `Edit Floor: ${floor.name}` : 'Add House Floor'}
        </h2>
        <button
          type="button"
          disabled={isBusy}
          onClick={onClose}
          aria-label="Close"
          className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 disabled:opacity-50 dark:hover:bg-slate-800"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="space-y-4">
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor={`${baseId}-name`} className="mb-1 block text-xs font-medium">
              Floor Name
            </label>
            <input
              id={`${baseId}-name`}
              type="text"
              required
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Basement, 1st Floor, Garage..."
              className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label htmlFor={`${baseId}-order`} className="mb-1 block text-xs font-medium">
              Level Order
            </label>
            <input
              id={`${baseId}-order`}
              type="number"
              value={levelOrder}
              onChange={(e) => setLevelOrder(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
        </div>

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label htmlFor={`${baseId}-width`} className="mb-1 block text-xs font-medium">
              Canvas Width (px)
            </label>
            <input
              id={`${baseId}-width`}
              type="number"
              min={200}
              max={6000}
              value={canvasWidth}
              onChange={(e) => setCanvasWidth(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label htmlFor={`${baseId}-height`} className="mb-1 block text-xs font-medium">
              Canvas Height (px)
            </label>
            <input
              id={`${baseId}-height`}
              type="number"
              min={200}
              max={6000}
              value={canvasHeight}
              onChange={(e) => setCanvasHeight(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
        </div>

          {isEdit && (
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3.5 space-y-3 dark:border-slate-800 dark:bg-slate-950/60">
              <div className="flex items-center justify-between gap-2">
                <div>
                  <div className="text-xs font-semibold">Floor Plan Background Underlay</div>
                  <div className="text-[11px] text-slate-500">
                    Optional PNG, JPEG, or WebP sketch/blueprint (max 10 MB)
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <label
                    className={`inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs font-medium dark:border-slate-700 dark:bg-slate-900 ${
                      isBusy
                        ? 'cursor-not-allowed opacity-50'
                        : 'cursor-pointer hover:bg-slate-100 dark:hover:bg-slate-800'
                    }`}
                  >
                    <Upload className="h-3.5 w-3.5" />
                    {uploadingBg ? 'Uploading...' : 'Upload Image'}
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      className="hidden"
                      disabled={isBusy}
                      onChange={(e) => {
                        const file = e.target.files?.[0];
                        e.target.value = '';
                        handleBgUpload(file);
                      }}
                    />
                  </label>
                  {backgroundImage && (
                    <button
                      type="button"
                      onClick={handleBgDelete}
                      disabled={isBusy}
                      className="rounded-lg border border-red-500/30 px-2.5 py-1.5 text-xs text-red-500 hover:bg-red-500/10 disabled:opacity-50"
                    >
                      Remove
                    </button>
                  )}
                </div>
              </div>

              <div>
                <div className="mb-1 flex justify-between text-xs">
                  <label htmlFor={`${baseId}-opacity`}>Background Opacity</label>
                  <span className="font-mono">{Math.round(opacity * 100)}%</span>
                </div>
                <input
                  id={`${baseId}-opacity`}
                  type="range"
                  min={0}
                  max={1}
                  step={0.05}
                  value={opacity}
                  onChange={(e) => setOpacity(Number.parseFloat(e.target.value))}
                  className="w-full"
                />
              </div>
            </div>
          )}

          {error && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500">
              {error}
            </div>
          )}

          {confirmDelete && isEdit && (
            <div className="rounded-xl border border-red-500/40 bg-red-500/10 p-3 text-xs text-red-600 dark:text-red-300">
              <p className="mb-2">
                Deleting <strong>{floor.name}</strong> will permanently remove{' '}
                <strong>{floor.rooms.length}</strong> rooms and{' '}
                <strong>{floor.fixtures.length}</strong> fixture pins.
              </p>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={handleDelete}
                  disabled={isBusy}
                  className="rounded-lg bg-red-600 px-3 py-1.5 font-semibold text-white disabled:opacity-50"
                >
                  Delete Floor
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmDelete(false)}
                  disabled={isBusy}
                  className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200 dark:hover:bg-slate-800"
                >
                  Keep Floor
                </button>
              </div>
            </div>
          )}

          <div className="flex items-center justify-between pt-2">
            {isEdit && !confirmDelete ? (
              <button
                type="button"
                onClick={() => setConfirmDelete(true)}
                disabled={isBusy}
                className="inline-flex items-center gap-1.5 rounded-lg border border-red-500/30 px-3 py-2 text-xs font-medium text-red-500 hover:bg-red-500/10 disabled:opacity-50"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Delete Floor
              </button>
            ) : (
              <div />
            )}

            <div className="flex gap-2">
              <button
                type="button"
                disabled={isBusy}
                onClick={onClose}
                className="rounded-lg border border-slate-300 px-4 py-2 text-xs font-medium disabled:opacity-50 dark:border-slate-700"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={isBusy}
                className="rounded-lg bg-amber-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-50"
              >
                {saving ? 'Saving...' : isEdit ? 'Save Floor' : 'Create Floor'}
              </button>
            </div>
          </div>
        </form>
    </Modal>
  );
}
