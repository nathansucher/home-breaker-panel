import { ChangeEvent, FormEvent, useId, useState } from 'react';
import { Trash2, Upload, X } from 'lucide-react';
import {
  createPanel,
  deletePanel,
  deletePanelPhoto,
  updatePanel,
  uploadPanelPhoto,
} from '../../api/panels';
import { ApiError } from '../../api/client';
import {
  BreakerStyle,
  BusType,
  ColumnLayout,
  PANEL_PRESETS,
  PanelDetail,
  PanelRole,
  PhaseLayout,
  UpsertPanelInput,
} from '../../types/panel';
import { Modal } from '../ui/Modal';

interface PanelEditorModalProps {
  panel: PanelDetail | null;
  onSaved: (panel: PanelDetail) => void;
  onPhotoChanged?: (panel: PanelDetail) => void;
  onDeleted: (panelId: string) => void;
  onClose: () => void;
}

export function PanelEditorModal({
  panel,
  onSaved,
  onPhotoChanged,
  onDeleted,
  onClose,
}: PanelEditorModalProps) {
  const isEdit = panel !== null;
  const baseId = useId();
  const titleId = `${baseId}-title`;

  const [name, setName] = useState(panel?.name ?? 'Main Panel');
  const [location, setLocation] = useState(panel?.location ?? '');
  const [panelRole, setPanelRole] = useState<PanelRole>(panel?.panel_role ?? 'main_service');
  const [busType, setBusType] = useState<BusType>(panel?.bus_type ?? 'main_breaker');
  const [breakerStyle, setBreakerStyle] = useState<BreakerStyle>(
    panel?.breaker_style ?? 'toggle'
  );
  const [columnLayout, setColumnLayout] = useState<ColumnLayout>(
    panel?.column_layout ?? 'odd_even'
  );
  const [phaseLayout, setPhaseLayout] = useState<PhaseLayout>(
    panel?.phase_layout ?? 'alternating_rows'
  );
  const [plugOnNeutral, setPlugOnNeutral] = useState(panel?.plug_on_neutral ?? false);
  const [totalSlots, setTotalSlots] = useState(String(panel?.total_slots ?? 40));
  const [splitUpperSlots, setSplitUpperSlots] = useState(
    String(panel?.split_upper_slots ?? 8)
  );
  const [mainAmperage, setMainAmperage] = useState(
    isEdit
      ? panel.main_amperage !== null
        ? String(panel.main_amperage)
        : ''
      : '200'
  );
  const [voltage, setVoltage] = useState(panel?.voltage ?? '120/240V');
  const [manufacturer, setManufacturer] = useState(panel?.manufacturer ?? '');
  const [modelNumber, setModelNumber] = useState(panel?.model_number ?? '');
  const [notes, setNotes] = useState(panel?.notes ?? '');
  const [sortOrder, setSortOrder] = useState(String(panel?.sort_order ?? 0));
  const [photoPath, setPhotoPath] = useState<string | null>(panel?.photo_path ?? null);

  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [uploadingPhoto, setUploadingPhoto] = useState(false);

  function applyPreset(presetId: string) {
    const preset = PANEL_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    const d = preset.defaults;
    if (d.name !== undefined) setName(d.name);
    if (d.location !== undefined) setLocation(d.location);
    if (d.panel_role !== undefined) setPanelRole(d.panel_role);
    if (d.bus_type !== undefined) setBusType(d.bus_type);
    if (d.breaker_style !== undefined) setBreakerStyle(d.breaker_style);
    if (d.column_layout !== undefined) setColumnLayout(d.column_layout);
    if (d.phase_layout !== undefined) setPhaseLayout(d.phase_layout);
    if (d.plug_on_neutral !== undefined) setPlugOnNeutral(d.plug_on_neutral);
    if (d.total_slots !== undefined) setTotalSlots(String(d.total_slots));
    if (d.split_upper_slots !== undefined) {
      setSplitUpperSlots(d.split_upper_slots ? String(d.split_upper_slots) : '8');
    }
    if (d.main_amperage !== undefined) {
      setMainAmperage(d.main_amperage ? String(d.main_amperage) : '');
    }
    if (d.voltage !== undefined) setVoltage(d.voltage);
    if (d.manufacturer !== undefined) setManufacturer(d.manufacturer);
  }

  function handleColumnLayoutChange(nextCol: ColumnLayout) {
    setColumnLayout(nextCol);
    if (nextCol === 'single') {
      setPhaseLayout('alternating_single');
    } else if (phaseLayout === 'alternating_single') {
      setPhaseLayout(breakerStyle === 'pushmatic' ? 'split_columns' : 'alternating_rows');
    }
  }

  function handleBreakerStyleChange(nextStyle: BreakerStyle) {
    setBreakerStyle(nextStyle);
    if (columnLayout !== 'single' && !isEdit) {
      setPhaseLayout(nextStyle === 'pushmatic' ? 'split_columns' : 'alternating_rows');
    }
  }

  function handleBusTypeChange(nextBus: BusType) {
    setBusType(nextBus);
    if (nextBus === 'split_bus') {
      setColumnLayout('odd_even');
      if (phaseLayout === 'alternating_single') {
        setPhaseLayout('split_columns');
      }
    }
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    setError(null);

    const parsedSlots = Number.parseInt(totalSlots, 10);
    if (!Number.isFinite(parsedSlots) || parsedSlots < 1 || parsedSlots > 120) {
      setError('Total slots must be between 1 and 120.');
      return;
    }

    if (columnLayout !== 'single' && parsedSlots % 2 !== 0) {
      setError('2-column panels must have an even total slots count.');
      return;
    }

    const parsedUpper =
      busType === 'split_bus' ? Number.parseInt(splitUpperSlots, 10) : null;
    if (
      busType === 'split_bus' &&
      (parsedUpper === null ||
        !Number.isFinite(parsedUpper) ||
        parsedUpper <= 0 ||
        parsedUpper >= parsedSlots ||
        parsedUpper % 2 !== 0)
    ) {
      setError(
        'Upper bus slots must be a positive even number strictly less than total slots.'
      );
      return;
    }

    const parsedAmps = mainAmperage.trim()
      ? Number.parseInt(mainAmperage, 10)
      : null;
    if (
      parsedAmps !== null &&
      (!Number.isFinite(parsedAmps) || parsedAmps < 1 || parsedAmps > 2000)
    ) {
      setError('Main amperage must be between 1 and 2000.');
      return;
    }

    const payload: UpsertPanelInput = {
      name: name.trim(),
      location: location.trim(),
      panel_role: panelRole,
      bus_type: busType,
      breaker_style: breakerStyle,
      column_layout: columnLayout,
      phase_layout: phaseLayout,
      plug_on_neutral: plugOnNeutral,
      total_slots: parsedSlots,
      split_upper_slots: parsedUpper,
      main_amperage: parsedAmps,
      voltage: voltage.trim() || '120/240V',
      manufacturer: manufacturer.trim(),
      model_number: modelNumber.trim(),
      notes,
      sort_order: Number.parseInt(sortOrder, 10) || 0,
    };

    setSaving(true);
    try {
      const saved = isEdit
        ? await updatePanel(panel.id, payload)
        : await createPanel(payload);
      onSaved(saved);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to save panel.');
    } finally {
      setSaving(false);
    }
  }

  async function handleDelete() {
    if (!panel) return;
    setSaving(true);
    setError(null);
    try {
      await deletePanel(panel.id);
      onDeleted(panel.id);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to delete panel.');
      setSaving(false);
    }
  }

  async function handlePhotoUpload(e: ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!panel || !file) return;
    setUploadingPhoto(true);
    setError(null);
    try {
      const updated = await uploadPanelPhoto(panel.id, file);
      setPhotoPath(updated.photo_path);
      onPhotoChanged?.(updated);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to upload photo.');
    } finally {
      setUploadingPhoto(false);
    }
  }

  async function handlePhotoDelete() {
    if (!panel) return;
    setUploadingPhoto(true);
    setError(null);
    try {
      const updated = await deletePanelPhoto(panel.id);
      setPhotoPath(updated.photo_path);
      onPhotoChanged?.(updated);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'Failed to remove photo.');
    } finally {
      setUploadingPhoto(false);
    }
  }

  const isBusy = saving || uploadingPhoto;
  const totalLinkedFixtures =
    panel?.breakers.reduce((sum, b) => sum + b.linked_fixture_count, 0) ?? 0;

  return (
    <Modal
      titleId={titleId}
      onClose={onClose}
      preventClose={isBusy}
      maxWidthClass="max-w-2xl"
    >
      <div className="mb-4 flex items-center justify-between">
        <h2 id={titleId} className="text-lg font-semibold">
          {isEdit ? `Edit Panel: ${panel.name}` : 'Add Electrical Panel'}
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

        {!isEdit && (
          <div className="mb-5">
            <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-slate-500">
              Quick Residential Presets
            </div>
            <div className="grid gap-2 sm:grid-cols-3">
              {PANEL_PRESETS.map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  onClick={() => applyPreset(preset.id)}
                  className="rounded-xl border border-slate-200 bg-slate-50 p-2.5 text-left transition hover:border-amber-500/70 dark:border-slate-700 dark:bg-slate-950/60"
                >
                  <div className="text-xs font-semibold text-amber-600 dark:text-amber-400">
                    {preset.label}
                  </div>
                  <div className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                    {preset.description}
                  </div>
                </button>
              ))}
            </div>
          </div>
        )}

        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="grid gap-3 sm:grid-cols-2">
            <div>
              <label htmlFor={`${baseId}-name`} className="mb-1 block text-xs font-medium">
                Panel Name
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
              <label htmlFor={`${baseId}-location`} className="mb-1 block text-xs font-medium">
                Physical Location
              </label>
              <input
                id={`${baseId}-location`}
                type="text"
                value={location}
                onChange={(e) => setLocation(e.target.value)}
                placeholder="Basement, Garage, Utility Closet..."
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label htmlFor={`${baseId}-role`} className="mb-1 block text-xs font-medium">
                Panel Role
              </label>
              <select
                id={`${baseId}-role`}
                value={panelRole}
                onChange={(e) => setPanelRole(e.target.value as PanelRole)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              >
                <option value="main_service">Main Service (Bonded)</option>
                <option value="subpanel">Subpanel (Isolated N/G)</option>
                <option value="meter_main">Meter-Main</option>
              </select>
            </div>

            <div>
              <label htmlFor={`${baseId}-bus`} className="mb-1 block text-xs font-medium">
                Bus Architecture
              </label>
              <select
                id={`${baseId}-bus`}
                value={busType}
                onChange={(e) => handleBusTypeChange(e.target.value as BusType)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              >
                <option value="main_breaker">Main Breaker</option>
                <option value="main_lug">Main Lug Only (MLO)</option>
                <option value="split_bus">Split-Bus (Bulldog Rule of 6)</option>
              </select>
            </div>

            <div>
              <label htmlFor={`${baseId}-style`} className="mb-1 block text-xs font-medium">
                Breaker Style
              </label>
              <select
                id={`${baseId}-style`}
                value={breakerStyle}
                onChange={(e) => handleBreakerStyleChange(e.target.value as BreakerStyle)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              >
                <option value="toggle">Standard Toggle</option>
                <option value="pushmatic">Bulldog Pushmatic</option>
              </select>
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label htmlFor={`${baseId}-col-layout`} className="mb-1 block text-xs font-medium">
                Column Numbering
              </label>
              <select
                id={`${baseId}-col-layout`}
                value={columnLayout}
                onChange={(e) => handleColumnLayoutChange(e.target.value as ColumnLayout)}
                disabled={busType === 'split_bus'}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950"
              >
                <option value="odd_even">Odd Left / Even Right</option>
                <option value="sequential">Sequential Columns</option>
                <option value="single">Single Column</option>
              </select>
            </div>

            <div>
              <label htmlFor={`${baseId}-phase-layout`} className="mb-1 block text-xs font-medium">
                L1 / L2 Phase Layout
              </label>
              <select
                id={`${baseId}-phase-layout`}
                value={phaseLayout}
                onChange={(e) => setPhaseLayout(e.target.value as PhaseLayout)}
                disabled={columnLayout === 'single'}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm disabled:opacity-60 dark:border-slate-700 dark:bg-slate-950"
              >
                {columnLayout === 'single' ? (
                  <option value="alternating_single">Alternating L1 / L2 (1-Col)</option>
                ) : (
                  <>
                    <option value="alternating_rows">Alternating Rows (Modern)</option>
                    <option value="split_columns">Split Columns L1/L2 (Pushmatic)</option>
                  </>
                )}
              </select>
            </div>

            <div>
              <label htmlFor={`${baseId}-total-slots`} className="mb-1 block text-xs font-medium">
                Total Slots
              </label>
              <input
                id={`${baseId}-total-slots`}
                type="number"
                min={columnLayout === 'single' ? 1 : 2}
                max={120}
                step={columnLayout === 'single' ? 1 : 2}
                required
                value={totalSlots}
                onChange={(e) => setTotalSlots(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-3">
            {busType === 'split_bus' && (
              <div>
                <label htmlFor={`${baseId}-upper-slots`} className="mb-1 block text-xs font-medium">
                  Upper Bus Slots
                </label>
                <input
                  id={`${baseId}-upper-slots`}
                  type="number"
                  min={2}
                  max={Math.max(2, (Number.parseInt(totalSlots, 10) || 20) - 2)}
                  step={2}
                  required
                  value={splitUpperSlots}
                  onChange={(e) => setSplitUpperSlots(e.target.value)}
                  className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
                />
              </div>
            )}
            <div>
              <label htmlFor={`${baseId}-main-amps`} className="mb-1 block text-xs font-medium">
                Service / Main Amps
              </label>
              <input
                id={`${baseId}-main-amps`}
                type="number"
                min={1}
                max={2000}
                value={mainAmperage}
                onChange={(e) => setMainAmperage(e.target.value)}
                placeholder="e.g. 200 (blank for MLO)"
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor={`${baseId}-voltage`} className="mb-1 block text-xs font-medium">
                Voltage
              </label>
              <input
                id={`${baseId}-voltage`}
                type="text"
                value={voltage}
                onChange={(e) => setVoltage(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-3">
            <div>
              <label htmlFor={`${baseId}-manufacturer`} className="mb-1 block text-xs font-medium">
                Manufacturer
              </label>
              <input
                id={`${baseId}-manufacturer`}
                type="text"
                value={manufacturer}
                onChange={(e) => setManufacturer(e.target.value)}
                placeholder="Bulldog, Square D, Eaton..."
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor={`${baseId}-model`} className="mb-1 block text-xs font-medium">
                Model Number
              </label>
              <input
                id={`${baseId}-model`}
                type="text"
                value={modelNumber}
                onChange={(e) => setModelNumber(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor={`${baseId}-sort-order`} className="mb-1 block text-xs font-medium">
                Display Order
              </label>
              <input
                id={`${baseId}-sort-order`}
                type="number"
                value={sortOrder}
                onChange={(e) => setSortOrder(e.target.value)}
                className="w-full rounded-lg border border-slate-300 bg-slate-50 px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>

          <label className="flex items-center gap-2 text-xs font-medium cursor-pointer">
            <input
              type="checkbox"
              checked={plugOnNeutral}
              onChange={(e) => setPlugOnNeutral(e.target.checked)}
              className="h-4 w-4 rounded border-slate-400 text-amber-500"
            />
            Plug-On Neutral (PoN) Bus Bar
          </label>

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

          {isEdit && (
            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3 dark:border-slate-800 dark:bg-slate-950/60">
              <div className="flex items-center justify-between gap-2">
                <div>
                  <div className="text-xs font-semibold">Physical Panel Photo</div>
                  <div className="text-[11px] text-slate-500">
                    PNG, JPEG, or WebP up to 10 MB
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <label
                    className={`inline-flex items-center gap-1.5 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs font-medium dark:border-slate-700 dark:bg-slate-900 ${
                      isBusy
                        ? 'pointer-events-none opacity-60'
                        : 'cursor-pointer hover:bg-slate-100 dark:hover:bg-slate-800'
                    }`}
                  >
                    <Upload className="h-3.5 w-3.5" />
                    {uploadingPhoto ? 'Uploading...' : 'Upload Photo'}
                    <input
                      type="file"
                      accept="image/png,image/jpeg,image/webp"
                      className="hidden"
                      disabled={isBusy}
                      onChange={handlePhotoUpload}
                    />
                  </label>
                  {photoPath && (
                    <button
                      type="button"
                      onClick={handlePhotoDelete}
                      disabled={isBusy}
                      className="rounded-lg border border-red-500/30 px-2.5 py-1.5 text-xs text-red-500 hover:bg-red-500/10 disabled:opacity-60"
                    >
                      Remove
                    </button>
                  )}
                </div>
              </div>
              {photoPath && (
                <img
                  src={`/api/uploads/${encodeURIComponent(photoPath)}`}
                  alt={`${panel.name} reference`}
                  className="mt-2.5 max-h-40 rounded-lg border border-slate-300 object-contain dark:border-slate-700"
                />
              )}
            </div>
          )}

          {error && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-500 dark:text-red-300">
              {error}
            </div>
          )}

          {confirmDelete && isEdit && (
            <div className="rounded-xl border border-red-500/40 bg-red-500/10 p-3 text-xs text-red-600 dark:text-red-300">
              <p className="font-semibold mb-1">
                Confirm Panel Deletion
              </p>
              <p className="mb-2">
                Deleting <strong>{panel.name}</strong> will permanently remove{' '}
                <strong>{panel.breakers.length}</strong> breakers and{' '}
                <strong>{panel.accessories.length}</strong> accessories, and unlink{' '}
                <strong>{totalLinkedFixtures}</strong> floor-plan fixtures.
              </p>
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={handleDelete}
                  disabled={isBusy}
                  className="rounded-lg bg-red-600 px-3 py-1.5 font-semibold text-white hover:bg-red-500 disabled:opacity-60"
                >
                  Delete Permanently
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmDelete(false)}
                  className="rounded-lg border border-slate-300 bg-white px-3 py-1.5 font-medium text-slate-700 hover:bg-slate-100 dark:border-slate-600 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
                >
                  Keep Panel
                </button>
              </div>
            </div>
          )}

          <div className="flex items-center justify-between pt-2">
            {isEdit && !confirmDelete ? (
              <button
                type="button"
                disabled={isBusy}
                onClick={() => setConfirmDelete(true)}
                className="inline-flex items-center gap-1.5 rounded-lg border border-red-500/30 px-3 py-2 text-xs font-medium text-red-500 hover:bg-red-500/10 disabled:opacity-50"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Delete Panel
              </button>
            ) : (
              <div />
            )}

            <div className="flex gap-2">
              <button
                type="button"
                disabled={isBusy}
                onClick={onClose}
                className="rounded-lg border border-slate-300 px-4 py-2 text-xs font-medium hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:hover:bg-slate-800"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={isBusy}
                className="rounded-lg bg-amber-500 px-4 py-2 text-xs font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-60"
              >
                {saving ? 'Saving...' : isEdit ? 'Save Changes' : 'Create Panel'}
              </button>
            </div>
          </div>
        </form>
    </Modal>
  );
}
