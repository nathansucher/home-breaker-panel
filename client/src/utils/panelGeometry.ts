import {
  Breaker,
  ColumnLayout,
  PanelDetail,
  PhaseLayout,
  SlotClaim,
} from '../types/panel';

export function getSlotPhaseLeg(
  slotNumber: number,
  columnLayout: ColumnLayout,
  phaseLayout: PhaseLayout,
  totalSlots: number
): 'L1' | 'L2' {
  if (phaseLayout === 'alternating_single') {
    return slotNumber % 2 === 1 ? 'L1' : 'L2';
  }
  if (phaseLayout === 'split_columns') {
    if (columnLayout === 'odd_even') {
      return slotNumber % 2 === 1 ? 'L1' : 'L2';
    }
    const half = Math.ceil(totalSlots / 2);
    return slotNumber <= half ? 'L1' : 'L2';
  }
  // alternating_rows
  if (columnLayout === 'odd_even') {
    const row = Math.floor((slotNumber - 1) / 2);
    return row % 2 === 0 ? 'L1' : 'L2';
  }
  if (columnLayout === 'sequential') {
    const half = Math.ceil(totalSlots / 2);
    const row = (slotNumber - 1) % half;
    return row % 2 === 0 ? 'L1' : 'L2';
  }
  return slotNumber % 2 === 1 ? 'L1' : 'L2';
}

export interface PanelRowSlots {
  rowIndex: number;
  leftSlot: number | null;
  rightSlot: number | null;
}

export function getPanelRows(panel: PanelDetail): PanelRowSlots[] {
  const rows: PanelRowSlots[] = [];
  if (panel.column_layout === 'single') {
    for (let s = 1; s <= panel.total_slots; s++) {
      rows.push({ rowIndex: s - 1, leftSlot: s, rightSlot: null });
    }
    return rows;
  }

  if (panel.column_layout === 'odd_even') {
    const count = Math.ceil(panel.total_slots / 2);
    for (let r = 0; r < count; r++) {
      const left = r * 2 + 1;
      const right = r * 2 + 2;
      rows.push({
        rowIndex: r,
        leftSlot: left <= panel.total_slots ? left : null,
        rightSlot: right <= panel.total_slots ? right : null,
      });
    }
    return rows;
  }

  // sequential: left 1..half, right half+1..total_slots
  const half = Math.ceil(panel.total_slots / 2);
  for (let r = 0; r < half; r++) {
    const left = r + 1;
    const right = half + r + 1;
    rows.push({
      rowIndex: r,
      leftSlot: left <= panel.total_slots ? left : null,
      rightSlot: right <= panel.total_slots ? right : null,
    });
  }
  return rows;
}

export type BreakerGeometryMode =
  | '1p_full'
  | '2p_vertical'
  | '2p_horizontal'
  | '3p_vertical'
  | 'tandem'
  | 'quad_2p';

function computeVerticalRowSlots(
  panel: PanelDetail,
  anchorSlot: number,
  spanRows: number
): number[] {
  const max = Math.max(1, panel.total_slots);
  const clampedAnchor = Math.max(1, Math.min(max, anchorSlot));

  let sectionMin = 1;
  let sectionMax = max;
  if (
    panel.bus_type === 'split_bus' &&
    panel.split_upper_slots &&
    panel.split_upper_slots > 0 &&
    panel.split_upper_slots < max
  ) {
    if (clampedAnchor <= panel.split_upper_slots) {
      sectionMin = 1;
      sectionMax = panel.split_upper_slots;
    } else {
      sectionMin = panel.split_upper_slots + 1;
      sectionMax = max;
    }
  }

  let step = 1;
  let colMin = sectionMin;
  let colMax = sectionMax;

  if (panel.column_layout === 'odd_even') {
    step = 2;
    if (clampedAnchor % 2 === 1) {
      colMin = sectionMin % 2 === 1 ? sectionMin : Math.min(sectionMax, sectionMin + 1);
      colMax = sectionMax % 2 === 1 ? sectionMax : Math.max(colMin, sectionMax - 1);
    } else {
      colMin = sectionMin % 2 === 0 ? sectionMin : Math.min(sectionMax, sectionMin + 1);
      colMax = sectionMax % 2 === 0 ? sectionMax : Math.max(colMin, sectionMax - 1);
    }
  } else if (panel.column_layout === 'sequential') {
    const half = Math.ceil(max / 2);
    if (clampedAnchor <= half) {
      colMin = Math.max(1, sectionMin);
      colMax = Math.min(half, sectionMax);
    } else {
      colMin = Math.max(half + 1, sectionMin);
      colMax = Math.min(max, sectionMax);
    }
  }

  const maxStart = colMax - step * (spanRows - 1);
  let start = maxStart >= colMin ? Math.max(colMin, Math.min(clampedAnchor, maxStart)) : colMin;
  if (step === 2 && (start - colMin) % 2 !== 0) {
    start = Math.max(colMin, start - 1);
  }

  const result: number[] = [];
  for (let i = 0; i < spanRows; i++) {
    const slot = start + i * step;
    if (slot <= colMax) {
      result.push(slot);
    }
  }
  return result;
}

export function defaultSlotsForMode(
  panel: PanelDetail,
  mode: BreakerGeometryMode,
  anchorSlot: number,
  half: 'A' | 'B' = 'A'
): SlotClaim[] {
  const max = Math.max(1, panel.total_slots);
  const safeAnchor = Math.max(1, Math.min(max, anchorSlot));

  switch (mode) {
    case '1p_full':
      return [
        { slot_number: safeAnchor, half_slot: 'A' },
        { slot_number: safeAnchor, half_slot: 'B' },
      ];
    case 'tandem':
      return [{ slot_number: safeAnchor, half_slot: half }];
    case '2p_vertical':
      return computeVerticalRowSlots(panel, safeAnchor, 2).flatMap((slot) => [
        { slot_number: slot, half_slot: 'A' as const },
        { slot_number: slot, half_slot: 'B' as const },
      ]);
    case '2p_horizontal': {
      let s1 = safeAnchor;
      let s2: number | null = null;

      if (panel.column_layout === 'odd_even') {
        s1 = safeAnchor % 2 === 1 ? safeAnchor : Math.max(1, safeAnchor - 1);
        if (s1 + 1 > max && s1 > 2) {
          s1 -= 2;
        }
        s2 = s1 + 1 <= max ? s1 + 1 : null;
      } else if (panel.column_layout === 'sequential') {
        const halfCol = Math.ceil(max / 2);
        s1 = safeAnchor <= halfCol ? safeAnchor : Math.max(1, safeAnchor - halfCol);
        if (s1 + halfCol > max && s1 > 1) {
          s1 = Math.max(1, max - halfCol);
        }
        const candidate = s1 + halfCol;
        s2 = candidate <= max && candidate !== s1 ? candidate : null;
      } else {
        s1 = max >= 2 ? Math.min(safeAnchor, max - 1) : safeAnchor;
        s2 = s1 + 1 <= max ? s1 + 1 : null;
      }

      const claims: SlotClaim[] = [
        { slot_number: s1, half_slot: 'A' },
        { slot_number: s1, half_slot: 'B' },
      ];
      if (s2 !== null) {
        claims.push(
          { slot_number: s2, half_slot: 'A' },
          { slot_number: s2, half_slot: 'B' }
        );
      }
      return claims;
    }
    case '3p_vertical':
      return computeVerticalRowSlots(panel, safeAnchor, 3).flatMap((slot) => [
        { slot_number: slot, half_slot: 'A' as const },
        { slot_number: slot, half_slot: 'B' as const },
      ]);
    case 'quad_2p': {
      const rowSlots = computeVerticalRowSlots(panel, safeAnchor, 2);
      const secondHalf: 'A' | 'B' = half === 'B' ? 'A' : 'B';
      if (rowSlots.length < 2) {
        return [{ slot_number: rowSlots[0], half_slot: half }];
      }
      return [
        { slot_number: rowSlots[0], half_slot: half },
        { slot_number: rowSlots[1], half_slot: secondHalf },
      ];
    }
  }
}

export function detectBreakerGeometryMode(
  breaker: Breaker,
  panel?: Pick<PanelDetail, 'column_layout' | 'total_slots'>
): BreakerGeometryMode {
  const uniqueSlots = Array.from(new Set(breaker.slots.map((s) => s.slot_number))).sort(
    (a, b) => a - b
  );
  if (breaker.poles === 1) {
    return breaker.slots.length === 1 ? 'tandem' : '1p_full';
  }
  if (breaker.poles === 3) {
    return '3p_vertical';
  }
  // poles === 2
  if (breaker.slots.length === 2) {
    return 'quad_2p';
  }
  if (uniqueSlots.length === 2) {
    const [s1, s2] = uniqueSlots;
    const layout = panel?.column_layout ?? 'odd_even';
    if (layout === 'odd_even' && s1 % 2 === 1 && s2 === s1 + 1) {
      return '2p_horizontal';
    }
    if (layout === 'sequential' && panel) {
      const half = Math.ceil(panel.total_slots / 2);
      if (s1 <= half && s2 === s1 + half) {
        return '2p_horizontal';
      }
    }
  }
  return '2p_vertical';
}

export function formatSlotSummary(slots: SlotClaim[]): string {
  if (slots.length === 0) return '—';
  const grouped = new Map<number, Set<'A' | 'B'>>();
  for (const s of slots) {
    if (!grouped.has(s.slot_number)) grouped.set(s.slot_number, new Set());
    grouped.get(s.slot_number)!.add(s.half_slot);
  }
  return Array.from(grouped.entries())
    .sort((a, b) => a[0] - b[0])
    .map(([num, halves]) => {
      if (halves.has('A') && halves.has('B')) return `${num}`;
      const half = halves.has('A') ? 'A' : 'B';
      return `${num}${half}`;
    })
    .join('/');
}
