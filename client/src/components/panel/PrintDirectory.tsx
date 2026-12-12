import { Fragment, useId } from 'react';
import { createPortal } from 'react-dom';
import { Printer, X } from 'lucide-react';
import { ACCESSORY_TYPE_LABELS, Breaker, PanelDetail } from '../../types/panel';
import { formatSlotSummary, getPanelRows } from '../../utils/panelGeometry';
import { useDialogBehavior } from '../ui/Modal';

interface PrintDirectoryProps {
  panel: PanelDetail;
  onClose: () => void;
}

function getDisplayLabel(b: Breaker): string {
  return (
    b.label ||
    (b.device_role === 'spare' ? 'Spare' : b.device_role === 'blank' ? 'Blank' : 'Unlabeled')
  );
}

function minHalfForSlot(b: Breaker, slotNum: number): string {
  const halves = b.slots
    .filter((s) => s.slot_number === slotNum)
    .map((s) => s.half_slot)
    .sort();
  return halves[0] ?? 'Z';
}

export function PrintDirectory({ panel, onClose }: PrintDirectoryProps) {
  const titleId = useId();
  const { dialogRef, handleBackdropPointerDown, handleBackdropClick } =
    useDialogBehavior({ onClose });
  const rows = getPanelRows(panel);
  const isSingleCol = panel.column_layout === 'single';

  const findBreakersForSlot = (slotNum: number | null): Breaker[] => {
    if (slotNum === null) return [];
    return panel.breakers
      .filter((b) => b.slots.some((s) => s.slot_number === slotNum))
      .sort(
        (a, b) =>
          minHalfForSlot(a, slotNum).localeCompare(minHalfForSlot(b, slotNum)) ||
          a.id.localeCompare(b.id)
      );
  };

  const hasSplitDividerBefore = (idx: number): boolean =>
    panel.bus_type === 'split_bus' &&
    Boolean(panel.split_upper_slots) &&
    rows[idx].leftSlot === panel.split_upper_slots! + 1;

  // Precompute horizontal 2-pole full-row spans and vertical multi-row spans.
  const horizontalBreakers = new Map<number, Breaker>();
  if (!isSingleCol) {
    rows.forEach((r, idx) => {
      const leftMatches = findBreakersForSlot(r.leftSlot);
      const rightMatches = findBreakersForSlot(r.rightSlot);
      if (
        leftMatches.length === 1 &&
        rightMatches.length === 1 &&
        leftMatches[0].id === rightMatches[0].id
      ) {
        const candidate = leftMatches[0];
        const rowSlots = new Set(
          [r.leftSlot, r.rightSlot].filter((s): s is number => s !== null)
        );
        if (candidate.slots.every((s) => rowSlots.has(s.slot_number))) {
          horizontalBreakers.set(idx, candidate);
        }
      }
    });
  }

  const leftSpans = new Map<number, number>();
  const rightSpans = new Map<number, number>();
  const coveredLeft = new Set<number>();
  const coveredRight = new Set<number>();

  const computeColumnSpans = (
    getSlot: (idx: number) => number | null,
    spans: Map<number, number>,
    covered: Set<number>
  ) => {
    for (let idx = 0; idx < rows.length; idx++) {
      if (covered.has(idx) || horizontalBreakers.has(idx)) continue;
      const matches = findBreakersForSlot(getSlot(idx));
      if (matches.length !== 1) continue;
      const breaker = matches[0];
      let span = 1;
      for (let k = idx + 1; k < rows.length; k++) {
        if (hasSplitDividerBefore(k) || horizontalBreakers.has(k)) break;
        const nextMatches = findBreakersForSlot(getSlot(k));
        if (nextMatches.length === 1 && nextMatches[0].id === breaker.id) {
          span++;
          covered.add(k);
        } else {
          break;
        }
      }
      if (span > 1) {
        spans.set(idx, span);
      }
    }
  };

  computeColumnSpans((idx) => rows[idx].leftSlot, leftSpans, coveredLeft);
  if (!isSingleCol) {
    computeColumnSpans((idx) => rows[idx].rightSlot, rightSpans, coveredRight);
  }

  const renderedBreakerIds = new Set<string>();

  const renderBreakerEntry = (b: Breaker) => {
    const displayLabel = getDisplayLabel(b);
    if (renderedBreakerIds.has(b.id)) {
      return (
        <div key={b.id} className="text-[11px] italic text-slate-600">
          ↳ Cont. of #{formatSlotSummary(b.slots)} — {displayLabel}
        </div>
      );
    }
    renderedBreakerIds.add(b.id);
    return (
      <div key={b.id} className="flex items-baseline justify-between gap-2 text-xs">
        <span className="font-semibold text-black">{displayLabel}</span>
        <span className="shrink-0 font-mono text-[10px] text-slate-700">
          {[
            b.amperage ? `${b.amperage}A` : null,
            `${b.poles}P`,
            b.protection_type !== 'standard' ? b.protection_type.toUpperCase() : null,
            b.wire_gauge,
            b.slots.length > 0 ? `#${formatSlotSummary(b.slots)}` : null,
          ]
            .filter(Boolean)
            .join(' · ')}
        </span>
      </div>
    );
  };

  const renderSlotCell = (slotNum: number | null) => {
    if (slotNum === null) return <span className="text-slate-400">—</span>;
    const matches = findBreakersForSlot(slotNum);
    if (matches.length === 0) {
      return <span className="text-slate-400 italic">Empty</span>;
    }
    return <div className="space-y-0.5">{matches.map(renderBreakerEntry)}</div>;
  };

  const roleLabel =
    panel.panel_role === 'main_service'
      ? 'Main Service (Bonded)'
      : panel.panel_role === 'meter_main'
        ? 'Meter-Main'
        : 'Subpanel (Isolated N/G)';

  const rowGroups: number[][] = [];
  rows.forEach((_, idx) => {
    const continuesFromPrev =
      idx > 0 && (coveredLeft.has(idx) || coveredRight.has(idx));
    if (continuesFromPrev && rowGroups.length > 0) {
      rowGroups[rowGroups.length - 1].push(idx);
    } else {
      rowGroups.push([idx]);
    }
  });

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
        className="mx-auto max-w-4xl space-y-4 outline-none"
      >
        <div className="no-print flex flex-wrap items-center justify-between gap-2 rounded-xl bg-slate-900 px-4 py-3 text-slate-100 border border-slate-700">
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

        <div className="print-sheet rounded-xl bg-white p-4 sm:p-6 text-black shadow-2xl border border-slate-300">
          {/* Header */}
          <div className="border-b-2 border-black pb-3 mb-4 flex flex-wrap items-start justify-between gap-4">
            <div>
              <h1 id={titleId} className="text-xl font-bold uppercase tracking-tight">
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
            <div className="mb-4 border-2 border-black bg-amber-100 px-3 py-2 text-xs font-bold uppercase print:[-webkit-print-color-adjust:exact] print:[print-color-adjust:exact]">
              WARNING — SPLIT-BUS PANEL: Multiple Mains. Turn off ALL upper-bus disconnects to de-energize panel.
            </div>
          )}

          {/* Directory Table */}
          <div className="overflow-x-auto print:overflow-visible">
            <table className="w-full border-collapse border border-black text-left">
            <thead>
              <tr className="break-inside-avoid bg-slate-200 text-[11px] uppercase print:[-webkit-print-color-adjust:exact] print:[print-color-adjust:exact]">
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
            {rowGroups.map((group, gIdx) => (
              <tbody
                key={gIdx}
                className={group.length <= 8 ? 'print-row-group' : undefined}
              >
                {group.map((idx) => {
                  const r = rows[idx];
                  const isSplitDivider = hasSplitDividerBefore(idx);
                  const horizontalBreaker = horizontalBreakers.get(idx);
                  const leftSpan = leftSpans.get(idx) ?? 1;
                  const rightSpan = rightSpans.get(idx) ?? 1;

                  return (
                    <Fragment key={r.rowIndex}>
                      {isSplitDivider && (
                        <tr className="break-inside-avoid bg-slate-300 print:[-webkit-print-color-adjust:exact] print:[print-color-adjust:exact]">
                          <td
                            colSpan={isSingleCol ? 2 : 4}
                            className="border border-black px-2 py-1 text-center text-[10px] font-bold uppercase tracking-wider"
                          >
                            Lower Bus Section (Fed by Lower-Bus Main)
                          </td>
                        </tr>
                      )}
                      <tr className="break-inside-avoid align-top">
                        <td className="border border-black px-2 py-1.5 text-center font-mono text-xs font-bold">
                          {r.leftSlot ?? ''}
                        </td>

                        {horizontalBreaker ? (
                          <>
                            <td colSpan={2} className="border border-black px-2 py-1.5 align-middle">
                              {renderBreakerEntry(horizontalBreaker)}
                            </td>
                            <td className="border border-black px-2 py-1.5 text-center font-mono text-xs font-bold">
                              {r.rightSlot ?? ''}
                            </td>
                          </>
                        ) : (
                          <>
                            {!coveredLeft.has(idx) && (
                              <td
                                rowSpan={leftSpan > 1 ? leftSpan : undefined}
                                className={`border border-black px-2 py-1.5 ${
                                  leftSpan > 1 ? 'align-middle' : 'align-top'
                                }`}
                              >
                                {renderSlotCell(r.leftSlot)}
                              </td>
                            )}
                            {!isSingleCol && (
                              <>
                                {!coveredRight.has(idx) && (
                                  <td
                                    rowSpan={rightSpan > 1 ? rightSpan : undefined}
                                    className={`border border-black px-2 py-1.5 ${
                                      rightSpan > 1 ? 'align-middle' : 'align-top'
                                    }`}
                                  >
                                    {renderSlotCell(r.rightSlot)}
                                  </td>
                                )}
                                <td className="border border-black px-2 py-1.5 text-center font-mono text-xs font-bold">
                                  {r.rightSlot ?? ''}
                                </td>
                              </>
                            )}
                          </>
                        )}
                      </tr>
                    </Fragment>
                  );
                })}
              </tbody>
            ))}
          </table>
          </div>

          {panel.accessories.length > 0 && (
            <div className="mt-4 border-t border-slate-400 pt-2">
              <div className="break-after-avoid text-xs font-bold uppercase mb-1">
                Panel Accessories &amp; External Equipment
              </div>
              <ul className="space-y-0.5 text-[11px]">
                {panel.accessories.map((a) => (
                  <li key={a.id} className="break-inside-avoid">
                    <strong>{a.name}</strong> (
                    {ACCESSORY_TYPE_LABELS[a.accessory_type] ??
                      a.accessory_type.replace('_', ' ')}
                    )
                    {a.breaker_label ? ` — Fed by ${a.breaker_label}` : ''}
                    {a.health_status !== 'unknown' ? ` · Status: ${a.health_status.toUpperCase()}` : ''}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      </div>
    </div>,
    document.body
  );
}
