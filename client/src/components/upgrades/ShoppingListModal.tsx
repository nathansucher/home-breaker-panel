import { useId } from 'react';
import { createPortal } from 'react-dom';
import { PackageCheck, Printer, X } from 'lucide-react';
import { ACCESSORY_TYPE_LABELS, DEVICE_ROLE_LABELS, DeviceRole } from '../../types/panel';
import { BomDto } from '../../types/upgrade';
import { useDialogBehavior } from '../ui/Modal';

interface ShoppingListModalProps {
  upgradeName: string;
  bom: BomDto;
  onClose: () => void;
}

export function ShoppingListModal({
  upgradeName,
  bom,
  onClose,
}: ShoppingListModalProps) {
  const titleId = useId();
  const { dialogRef, handleBackdropPointerDown, handleBackdropClick } =
    useDialogBehavior({ onClose });

  return createPortal(
    <div
      className="print-only-container fixed inset-0 z-50 overflow-y-auto bg-black/80 p-4 sm:p-8 backdrop-blur-xs"
      onPointerDown={handleBackdropPointerDown}
      onClick={handleBackdropClick}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        className="mx-auto max-w-3xl space-y-4 outline-none"
      >
        <div className="no-print flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-700 bg-slate-900 px-4 py-3 text-slate-100">
          <div className="flex items-center gap-2 text-sm font-medium">
            <PackageCheck className="h-4 w-4 text-amber-400" />
            Parts &amp; Shopping List (BOM) — {upgradeName}
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => window.print()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-amber-400"
            >
              <Printer className="h-3.5 w-3.5" />
              Print BOM
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-slate-700 p-1.5 text-slate-300 hover:bg-slate-800"
              aria-label="Close"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="print-sheet rounded-xl border border-slate-300 bg-white p-4 sm:p-6 text-black shadow-2xl space-y-5">
          <div className="border-b-2 border-black pb-3">
            <h1 id={titleId} className="text-lg font-bold uppercase tracking-tight">
              Panel Upgrade Shopping List (BOM)
            </h1>
            <p className="text-xs text-slate-700 mt-0.5">
              Plan: <strong>{upgradeName}</strong>
            </p>
          </div>

          {/* Target Panel Enclosure */}
          <div className="break-inside-avoid">
            <h2 className="break-after-avoid text-xs font-bold uppercase tracking-wider text-slate-700 mb-1.5">
              1. Target Load Center / Enclosure
            </h2>
            <div className="rounded-lg border border-slate-300 bg-slate-50 p-3 text-xs print:[-webkit-print-color-adjust:exact] print:[print-color-adjust:exact]">
              <div className="font-semibold text-sm">{bom.target_panel_name}</div>
              <div className="text-slate-700 mt-0.5">
                {[
                  bom.target_manufacturer || null,
                  bom.target_model_number || null,
                  bom.main_amperage ? `${bom.main_amperage}A` : null,
                  `${bom.total_slots} Spaces`,
                  bom.plug_on_neutral
                    ? 'Plug-On Neutral (PoN) Bus'
                    : 'Standard Neutral (Pigtail Breakers)',
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </div>
            </div>
          </div>

          {/* Grouped New Breakers */}
          <div>
            <h2 className="break-after-avoid text-xs font-bold uppercase tracking-wider text-slate-700 mb-1.5">
              2. Circuit Breakers ({bom.breaker_groups.reduce((s, g) => s + g.quantity, 0)} total)
            </h2>
            {bom.breaker_groups.length === 0 ? (
              <p className="text-xs text-slate-500 italic">
                No breakers placed on the target panel yet.
              </p>
            ) : (
              <div className="overflow-x-auto print:overflow-visible">
                <table className="w-full border-collapse border border-black text-left text-xs">
                <thead>
                  <tr className="break-inside-avoid bg-slate-200 text-[11px] uppercase print:[-webkit-print-color-adjust:exact] print:[print-color-adjust:exact]">
                    <th className="w-12 border border-black px-2 py-1 text-center">Qty</th>
                    <th className="border border-black px-2 py-1">Specification</th>
                    <th className="border border-black px-2 py-1">Role</th>
                    <th className="border border-black px-2 py-1">Circuits</th>
                  </tr>
                </thead>
                <tbody>
                  {bom.breaker_groups.map((g, i) => (
                    <tr key={i} className="break-inside-avoid align-top">
                      <td className="border border-black px-2 py-1.5 text-center font-bold">
                        {g.quantity}
                      </td>
                      <td className="border border-black px-2 py-1.5 font-semibold">
                        {g.amperage ? `${g.amperage}A` : '—'} · {g.poles}-Pole ·{' '}
                        {g.protection_type.toUpperCase()}
                      </td>
                      <td className="border border-black px-2 py-1.5">
                        {DEVICE_ROLE_LABELS[g.device_role as DeviceRole] ?? g.device_role}
                      </td>
                      <td className="border border-black px-2 py-1.5 text-[11px] text-slate-700">
                        {g.labels.join(', ')}
                      </td>
                    </tr>
                  ))}
                  {bom.filler_plate_count > 0 && (
                    <tr className="break-inside-avoid">
                      <td className="border border-black px-2 py-1.5 text-center font-bold">
                        {bom.filler_plate_count}
                      </td>
                      <td className="border border-black px-2 py-1.5 font-semibold">
                        Filler Plates / Blanks
                      </td>
                      <td className="border border-black px-2 py-1.5">Cover Blank</td>
                      <td className="border border-black px-2 py-1.5 text-[11px] text-slate-700">
                        Unused spaces
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
              </div>
            )}
          </div>

          {/* New Accessories */}
          <div>
            <h2 className="break-after-avoid text-xs font-bold uppercase tracking-wider text-slate-700 mb-1.5">
              3. New Accessories to Purchase ({bom.new_accessories.length})
            </h2>
            {bom.new_accessories.length === 0 ? (
              <p className="text-xs text-slate-500">None added.</p>
            ) : (
              <ul className="list-disc pl-5 text-xs space-y-1">
                {bom.new_accessories.map((a) => (
                  <li key={a.id} className="break-inside-avoid">
                    <strong>{a.name}</strong> (
                    {ACCESSORY_TYPE_LABELS[a.accessory_type] ??
                      a.accessory_type.replace('_', ' ')}
                    )
                    {a.manufacturer || a.model_number
                      ? ` — ${[a.manufacturer, a.model_number].filter(Boolean).join(' ')}`
                      : ''}
                  </li>
                ))}
              </ul>
            )}
          </div>

          {/* Carried-Over Accessories */}
          <div>
            <h2 className="break-after-avoid text-xs font-bold uppercase tracking-wider text-slate-700 mb-1.5">
              4. Carried-Over Existing Accessories ({bom.carried_over_accessories.length})
            </h2>
            {bom.carried_over_accessories.length === 0 ? (
              <p className="text-xs text-slate-500">None marked for transfer.</p>
            ) : (
              <ul className="list-disc pl-5 text-xs space-y-1">
                {bom.carried_over_accessories.map((a) => (
                  <li key={a.id} className="break-inside-avoid">
                    <strong>{a.name}</strong> (reuse from existing panel)
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      </div>
    </div>,
    document.body
  );
}
