import { FormEvent, useEffect, useState } from 'react';
import { Trash2, X } from 'lucide-react';
import { createFixture, deleteFixture, updateFixture } from '../../api/floors';
import { getPanel, listPanels } from '../../api/panels';
import { ApiError } from '../../api/client';
import {
  FIXTURE_TYPE_META,
  Fixture,
  FixtureType,
  FloorDetail,
} from '../../types/floor';
import { PanelDetail, PanelSummary } from '../../types/panel';
import { formatSlotSummary } from '../../utils/panelGeometry';

interface FixtureEditorModalProps {
  floor: FloorDetail;
  fixture: Fixture | null;
  initialPos?: { x: number; y: number };
  onSaved: () => void;
  onDeleted: () => void;
  onClose: () => void;
}

export function FixtureEditorModal({
  floor,
  fixture,
  initialPos = { x: 200, y: 200 },
  onSaved,
  onDeleted,
  onClose,
}: FixtureEditorModalProps) {
  const isEdit = fixture !== null;

  const [name, setName] = useState(fixture?.name ?? '');
  const [fixtureType, setFixtureType] = useState<FixtureType>(
    fixture?.fixture_type ?? 'outlet'
  );
  const [roomId, setRoomId] = useState(fixture?.room_id ?? '');
  const [panels, setPanels] = useState<PanelSummary[]>([]);
  const [selectedPanelId, setSelectedPanelId] = useState(fixture?.panel_id ?? '');
  const [panelDetail, setPanelDetail] = useState<PanelDetail | null>(null);
  const [breakerId, setBreakerId] = useState(fixture?.breaker_id ?? '');
  const [protectedById, setProtectedById] = useState(
    fixture?.protected_by_fixture_id ?? ''
  );
  const [linkedPanelId, setLinkedPanelId] = useState(fixture?.linked_panel_id ?? '');
  const [notes, setNotes] = useState(fixture?.notes ?? '');
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    listPanels('active')
      .then((list) => {
        setPanels(list);
        if (!selectedPanelId && list.length > 0 && !fixture?.breaker_id) {
          setSelectedPanelId(list[0].id);
        }
      })
      .catch(() => {});
  }, [fixture?.breaker_id, selectedPanelId]);

  useEffect(() => {
    if (!selectedPanelId) {
      setPanelDetail(null);
      return;
    }
    getPanel(selectedPanelId)
      .then(setPanelDetail)
      .catch(() => setPanelDetail(null));
  }, [selectedPanelId]);

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setSaving(true);

    const payload = {
      room_id: roomId || null,
      breaker_id: breakerId || null,
      protected_by_fixture_id: protectedById || null,
      linked_panel_id:
        fixtureType === 'panel_location' && linkedPanelId ? linkedPanelId : null,
      name: name.trim(),
      fixture_type: fixtureType,
      x: fixture?.x ?? initialPos.x,
      y: fixture?.y ?? initialPos.y,
      notes,
      auto_resolve_room: !isEdit && !roomId,
    };

    try {
      if (isEdit) {
        await updateFixture(fixture.id, payload);
      } else {
        await createFixture(floor.id, payload);
      }
      onSaved();
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to save fixture.');
      setSaving(false);
    }
  }

  async function handleDelete() {
    if (!fixture) return;
    setSaving(true);
    try {
      await deleteFixture(fixture.id);
      onDeleted();
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to delete fixture.');
      setSaving(false);
    }
  }

  const upstreamGfciCandidates = floor.fixtures.filter(
    (f) =>
      f.id !== fixture?.id &&
      (f.fixture_type === 'gfci_outlet' || f.fixture_type === 'dead_front_gfci')
  );

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-xs">
      <div className="max-h-[90vh] w-full max-w-lg overflow-y-auto rounded-2xl border border-slate-200 bg-white p-6 shadow-2xl dark:border-slate-800 dark:bg-slate-900">
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-base font-semibold">
            {isEdit ? `Edit Fixture: ${fixture.name}` : 'Place Electrical Fixture'}
          </h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-100 dark:hover:bg-slate-800"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="space-y-3.5">
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-xs font-medium">Fixture Name</label>
              <input
                type="text"
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="North Wall Outlet, Fridge, Hall Light..."
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>

            <div>
              <label className="mb-1 block text-xs font-medium">Fixture Type</label>
              <select
                value={fixtureType}
                onChange={(e) => setFixtureType(e.target.value as FixtureType)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
              >
                {(Object.keys(FIXTURE_TYPE_META) as FixtureType[]).map((t) => (
                  <option key={t} value={t}>
                    {FIXTURE_TYPE_META[t].label}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium">Room</label>
            <select
              value={roomId}
              onChange={(e) => setRoomId(e.target.value)}
              className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
            >
              <option value="">
                {isEdit ? 'Unassigned / Outside Room' : 'Auto-detect from pin location'}
              </option>
              {floor.rooms.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </select>
          </div>

          {fixtureType === 'panel_location' ? (
            <div>
              <label className="mb-1 block text-xs font-medium">
                Linked Electrical Panel (Click pin to jump)
              </label>
              <select
                value={linkedPanelId}
                onChange={(e) => setLinkedPanelId(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-2.5 py-2 text-xs dark:border-slate-700 dark:bg-slate-950"
              >
                <option value="">— Select Panel —</option>
                {panels.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.location || `${p.total_slots} spaces`})
                  </option>
                ))}
              </select>
            </div>
          ) : (
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3 space-y-2.5 dark:border-slate-800 dark:bg-slate-950/60">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-500">
                Circuit Assignment
              </div>
              <div className="grid gap-2.5 sm:grid-cols-2">
                <div>
                  <label className="mb-1 block text-[11px] font-medium">Panel</label>
                  <select
                    value={selectedPanelId}
                    onChange={(e) => {
                      setSelectedPanelId(e.target.value);
                      setBreakerId('');
                    }}
                    className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                  >
                    <option value="">— Select Panel —</option>
                    {panels.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </div>

                <div>
                  <label className="mb-1 block text-[11px] font-medium">Breaker</label>
                  <select
                    value={breakerId}
                    onChange={(e) => setBreakerId(e.target.value)}
                    className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                  >
                    <option value="">Unassigned (TBD)</option>
                    {panelDetail?.breakers
                      .filter((b) => b.device_role !== 'blank')
                      .map((b) => (
                        <option key={b.id} value={b.id}>
                          #{formatSlotSummary(b.slots)} · {b.label || 'Unnamed'} (
                          {b.amperage ?? '—'}A)
                        </option>
                      ))}
                  </select>
                </div>
              </div>

              <div>
                <label className="mb-1 block text-[11px] font-medium">
                  Upstream GFCI Protection (LOAD side)
                </label>
                <select
                  value={protectedById}
                  onChange={(e) => setProtectedById(e.target.value)}
                  className="w-full rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                >
                  <option value="">None / Direct from Breaker</option>
                  {upstreamGfciCandidates.map((g) => (
                    <option key={g.id} value={g.id}>
                      {g.name} ({g.room_name || floor.name})
                    </option>
                  ))}
                </select>
              </div>
            </div>
          )}

          <div>
            <label className="mb-1 block text-xs font-medium">Notes</label>
            <textarea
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

          <div className="flex items-center justify-between pt-2">
            {isEdit ? (
              <button
                type="button"
                onClick={handleDelete}
                disabled={saving}
                className="inline-flex items-center gap-1.5 rounded-lg border border-red-500/30 px-3 py-2 text-xs font-medium text-red-500 hover:bg-red-500/10"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Delete
              </button>
            ) : (
              <div />
            )}

            <div className="flex gap-2">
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
                {saving ? 'Saving...' : isEdit ? 'Save Fixture' : 'Place Fixture'}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
