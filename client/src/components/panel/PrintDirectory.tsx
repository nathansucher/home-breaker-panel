import { Fragment } from 'react';
import { Printer, X } from 'lucide-react';
import { Breaker, PanelDetail } from '../../types/panel';
import { formatSlotSummary, getPanelRows } from '../../utils/panelGeometry';

interface PrintDirectoryProps {
  panel: PanelDetail;
  onClose: () => void;
}

export function PrintDirectory({ panel, onClose }: PrintDirectoryProps) {
  const rows = getPanelRows(panel);
  const isSingleCol = panel.column_layout === 'single';

  const findBreakersForSlot = (slotNum: number | null): Breaker[] => {
    if (slotNum === null) return [];
    return panel.breakers.filter((b) =>
      b.slots.some((s) => s.slot_number === slotNum)
    );
  };

  const renderSlotCell = (slotNum: number | null) => {
    if (slotNum === null) return <span className="text-slate-400">—</span>;
    const matches = findBreakersForSlot(slotNum);
    if (matches.length === 0) {
      return <span className="text-slate-400 italic">Empty</span>;
    }
    return (
      <div className="space-y-0.5">
        {matches.map((b) => (
          <div key={b.id} className="flex items-baseline justify-between gap-2 text-xs">
            <span className="font-semibold text-black">
              {b.label || (b.device_role === 'spare' ? 'Spare' : b.device_role === 'blank' ? 'Blank' : 'Unlabeled')}
            </span>
            <span className="shrink-0 font-mono text-[10px] text-slate-700">
              {[
                b.amperage ? `${b.amperage}A` : null,
                `${b.poles}P`,
                b.protection_type !== 'standard' ? b.protection_type.toUpperCase() : null,
                b.wire_gauge,
                b.slots.length === 1 ? `#${formatSlotSummary(b.slots)}` : null,
              ]
                .filter(Boolean)
                .join(' · ')}
            </span>
          </div>
        ))}
      </div>
    );
  };

  const roleLabel =
    panel.panel_role === 'main_service'
      ? 'Main Service (Bonded)'
      : panel.panel_role === 'meter_main'
        ? 'Meter-Main'
        : 'Subpanel (Isolated N/G)';

  return (
    <div className="print-only-container fixed inset-0 z-50 overflow-y-auto bg-black/80 p-4 sm:p-8 backdrop-blur-xs">
      <div className="mx-auto max-w-4xl space-y-4">
        <div className="no-print flex items-center justify-between rounded-xl bg-slate-900 px-4 py-3 text-slate-100 border border-slate-700">
          <div className="text-sm font-medium">
            Printable Panel Directory — {panel.name}
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => window.print()}
              className="inline-flex items-center gap-1.5 rounded-lg bg-amber-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-amber-400"
            >
              <Printer className="h-3.5 w-3.5" />
              Print Directory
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

        <div className="print-sheet rounded-xl bg-white p-6 text-black shadow-2xl border border-slate-300">
          {/* Header */}
          <div className="border-b-2 border-black pb-3 mb-4 flex flex-wrap items-start justify-between gap-4">
            <div>
              <h1 className="text-xl font-bold uppercase tracking-tight">
                {panel.name} — Circuit Directory
              </h1>
              <p className="text-xs text-slate-700 mt-0.5">
                {[
                  panel.location ? `Location: ${panel.location}` : null,
                  panel.main_amperage ? `Main/Service: ${panel.main_amperage}A` : null,
                  `Voltage: ${panel.voltage}`,
                  `Role: ${roleLabel}`,
                  panel.fed_by
                    ? `Fed from: ${panel.fed_by.panel_name} (${panel.fed_by.breaker_label || 'Feeder'})`
                    : null,
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </p>
              {(panel.manufacturer || panel.model_number) && (
                <p className="text-[11px] text-slate-600 mt-0.5">
                  Equipment: {[panel.manufacturer, panel.model_number].filter(Boolean).join(' ')} ·{' '}
                  {panel.total_slots} Spaces
                </p>
              )}
            </div>
            <div className="text-right text-[11px] text-slate-600">
              Printed {new Date().toLocaleDateString()}
            </div>
          </div>

          {panel.bus_type === 'split_bus' && (
            <div className="mb-4 border-2 border-black bg-amber-100 px-3 py-2 text-xs font-bold uppercase">
              WARNING — SPLIT-BUS PANEL: Multiple Mains. Turn off ALL upper-bus disconnects to de-energize panel.
            </div>
          )}

          {/* Directory Table */}
          <table className="w-full border-collapse border border-black text-left">
            <thead>
              <tr className="bg-slate-200 text-[11px] uppercase">
                <th className="w-12 border border-black px-2 py-1 text-center">Slot</th>
                <th className="border border-black px-2 py-1">Circuit Description</th>
                {!isSingleCol && (
                  <>
                    <th className="border border-black px-2 py-1">Circuit Description</th>
                    <th className="w-12 border border-black px-2 py-1 text-center">Slot</th>
                  </>
                )}
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => {
                const isSplitDivider =
                  panel.bus_type === 'split_bus' &&
                  panel.split_upper_slots &&
                  r.leftSlot === panel.split_upper_slots + 1;
                return (
                  <Fragment key={r.rowIndex}>
                    {isSplitDivider && (
                      <tr className="bg-slate-300">
                        <td
                          colSpan={isSingleCol ? 2 : 4}
                          className="border border-black px-2 py-1 text-center text-[10px] font-bold uppercase tracking-wider"
                        >
                          Lower Bus Section (Fed by Lower-Bus Main)
                        </td>
                      </tr>
                    )}
                    <tr className="align-top">
                      <td className="border border-black px-2 py-1.5 text-center font-mono text-xs font-bold">
                        {r.leftSlot ?? ''}
                      </td>
                      <td className="border border-black px-2 py-1.5">
                        {renderSlotCell(r.leftSlot)}
                      </td>
                      {!isSingleCol && (
                        <>
                          <td className="border border-black px-2 py-1.5">
                            {renderSlotCell(r.rightSlot)}
                          </td>
                          <td className="border border-black px-2 py-1.5 text-center font-mono text-xs font-bold">
                            {r.rightSlot ?? ''}
                          </td>
                        </>
                      )}
                    </tr>
                  </Fragment>
                );
              })}
            </tbody>
          </table>

          {panel.accessories.length > 0 && (
            <div className="mt-4 border-t border-slate-400 pt-2">
              <div className="text-xs font-bold uppercase mb-1">
                Panel Accessories &amp; External Equipment
              </div>
              <ul className="space-y-0.5 text-[11px]">
                {panel.accessories.map((a) => (
                  <li key={a.id}>
                    <strong>{a.name}</strong> ({a.accessory_type.replace('_', ' ')})
                    {a.breaker_label ? ` — Fed by ${a.breaker_label}` : ''}
                    {a.health_status !== 'unknown' ? ` · Status: ${a.health_status.toUpperCase()}` : ''}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
