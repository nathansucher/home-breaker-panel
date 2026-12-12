import { FormEvent, useId, useState } from 'react';
import { AlertTriangle, Shapes, Trash2, X } from 'lucide-react';
import { deleteRoom, updateRoom } from '../../api/floors';
import { ApiError } from '../../api/client';
import { Point2D, ROOM_COLOR_PRESETS, Room } from '../../types/floor';
import { polygonBounds, rectToLShapePoints } from '../../utils/floorGeometry';
import { Modal } from '../ui/Modal';

interface RoomEditorModalProps {
  room: Room;
  onSaved: () => void;
  onDeleted: () => void;
  onClose: () => void;
}

export function RoomEditorModal({
  room,
  onSaved,
  onDeleted,
  onClose,
}: RoomEditorModalProps) {
  const baseId = useId();
  const titleId = `${baseId}-title`;
  const [name, setName] = useState(room.name);
  const [color, setColor] = useState(room.color);
  const [notes, setNotes] = useState(room.notes);
  const [points, setPoints] = useState<Point2D[] | null>(room.points);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setSaving(true);

    const bounds = points ? polygonBounds(points) : {
      x: room.x,
      y: room.y,
      width: room.width,
      height: room.height,
    };

    try {
      await updateRoom(room.id, {
        name: name.trim(),
        ...bounds,
        points,
        color,
        notes,
        translate_fixtures: false,
      });
      onSaved();
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to update room.');
      setSaving(false);
    }
  }

  async function handleDelete() {
    setSaving(true);
    try {
      await deleteRoom(room.id);
      onDeleted();
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to delete room.');
      setSaving(false);
    }
  }

  return (
    <Modal titleId={titleId} onClose={onClose} preventClose={saving} maxWidthClass="max-w-md">
      <div className="mb-4 flex items-center justify-between">
        <h2 id={titleId} className="text-base font-semibold">
          Edit Room: {room.name}
        </h2>
        <button
          type="button"
          disabled={saving}
          onClick={onClose}
          aria-label="Close"
          className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 disabled:opacity-50 dark:hover:bg-slate-800"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <form onSubmit={handleSubmit} className="space-y-4">
        <div>
          <label htmlFor={`${baseId}-name`} className="mb-1 block text-xs font-medium">
            Room Name
          </label>
          <input
            id={`${baseId}-name`}
            type="text"
            required
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
          />
        </div>

        <div>
          <label htmlFor={`${baseId}-color`} className="mb-1.5 block text-xs font-medium">
            Room Color
          </label>
          <div className="flex flex-wrap items-center gap-2">
            {ROOM_COLOR_PRESETS.map((preset) => (
              <button
                key={preset}
                type="button"
                aria-label={`Select color ${preset}`}
                aria-pressed={color === preset}
                onClick={() => setColor(preset)}
                className={`h-7 w-7 rounded-lg border-2 ${
                  color === preset ? 'border-amber-400 scale-110' : 'border-transparent'
                }`}
                style={{ backgroundColor: preset }}
              />
            ))}
            <input
              id={`${baseId}-color`}
              type="color"
              value={color}
              onChange={(e) => setColor(e.target.value)}
              className="h-7 w-9 cursor-pointer rounded-md border border-slate-300 bg-transparent"
            />
          </div>
        </div>

          <div className="flex items-center justify-between rounded-xl border border-slate-200 bg-slate-50 p-3 text-xs dark:border-slate-800 dark:bg-slate-950/60">
            <div>
              <div className="font-medium">
                Shape: {points ? `Polygon (${points.length} vertices)` : 'Rectangle'}
              </div>
              <div className="text-[11px] text-slate-500">
                Convert to L-shape and drag vertex handles on the canvas.
              </div>
            </div>
            {!points ? (
              <button
                type="button"
                onClick={() => setPoints(rectToLShapePoints(room))}
                className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-medium hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900"
              >
                <Shapes className="h-3.5 w-3.5" />
                Make L-Shape
              </button>
            ) : (
              <button
                type="button"
                onClick={() => setPoints(null)}
                className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-medium hover:bg-slate-100 dark:border-slate-700 dark:bg-slate-900"
              >
                Reset to Rect
              </button>
            )}
          </div>

          <div>
            <label htmlFor={`${baseId}-notes`} className="mb-1 block text-xs font-medium">
              Notes
            </label>
            <textarea
              id={`${baseId}-notes`}
              rows={2}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>

          {error && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500">
              {error}
            </div>
          )}

          {confirmDelete && (
            <div className="rounded-xl border border-red-500/40 bg-red-500/10 p-3 text-xs text-red-600 dark:text-red-300">
              <div className="mb-1 flex items-center gap-1.5 font-semibold">
                <AlertTriangle className="h-4 w-4" />
                Confirm Room Deletion
              </div>
              <p className="mb-2">
                Delete room <strong>{room.name}</strong>? Contained fixture pins will remain on the floor plan with no room assigned.
              </p>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={handleDelete}
                  disabled={saving}
                  className="rounded-lg bg-red-600 px-3 py-1.5 font-semibold text-white hover:bg-red-500 disabled:opacity-50"
                >
                  {saving ? 'Deleting...' : 'Confirm Delete'}
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmDelete(false)}
                  disabled={saving}
                  className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-600 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
                >
                  Keep Room
                </button>
              </div>
            </div>
          )}

          <div className="flex items-center justify-between pt-2">
            {!confirmDelete ? (
              <button
                type="button"
                onClick={() => setConfirmDelete(true)}
                disabled={saving}
                className="inline-flex items-center gap-1.5 rounded-lg border border-red-500/30 px-3 py-2 text-xs font-medium text-red-500 hover:bg-red-500/10"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Delete Room
              </button>
            ) : (
              <div />
            )}

            <div className="flex gap-2">
              <button
                type="button"
                disabled={saving}
                onClick={onClose}
                className="rounded-lg border border-slate-300 px-3.5 py-2 text-xs disabled:opacity-50 dark:border-slate-700"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={saving}
                className="rounded-lg bg-amber-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-50"
              >
                {saving ? 'Saving...' : 'Save Room'}
              </button>
            </div>
          </div>
        </form>
    </Modal>
  );
}
