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

export function defaultSlotsForMode(
  panel: PanelDetail,
  mode: BreakerGeometryMode,
  anchorSlot: number,
  half: 'A' | 'B' = 'A'
): SlotClaim[] {
  const step = panel.column_layout === 'odd_even' ? 2 : 1;
  const max = panel.total_slots;

  switch (mode) {
    case '1p_full':
      return [
        { slot_number: anchorSlot, half_slot: 'A' },
        { slot_number: anchorSlot, half_slot: 'B' },
      ];
    case 'tandem':
      return [{ slot_number: anchorSlot, half_slot: half }];
    case '2p_vertical': {
      const s2 = Math.min(anchorSlot + step, max);
      return [
        { slot_number: anchorSlot, half_slot: 'A' },
        { slot_number: anchorSlot, half_slot: 'B' },
        { slot_number: s2, half_slot: 'A' },
        { slot_number: s2, half_slot: 'B' },
      ];
    }
    case '2p_horizontal': {
      let s1 = anchorSlot;
      let s2 = anchorSlot + 1;
      if (panel.column_layout === 'odd_even') {
        s1 = anchorSlot % 2 === 1 ? anchorSlot : Math.max(1, anchorSlot - 1);
        s2 = Math.min(s1 + 1, max);
      } else if (panel.column_layout === 'sequential') {
        const halfCol = Math.ceil(max / 2);
        s1 = anchorSlot <= halfCol ? anchorSlot : Math.max(1, anchorSlot - halfCol);
        s2 = Math.min(s1 + halfCol, max);
      }
      return [
        { slot_number: s1, half_slot: 'A' },
        { slot_number: s1, half_slot: 'B' },
        { slot_number: s2, half_slot: 'A' },
        { slot_number: s2, half_slot: 'B' },
      ];
    }
    case '3p_vertical': {
      const s2 = Math.min(anchorSlot + step, max);
      const s3 = Math.min(anchorSlot + step * 2, max);
      return [
        { slot_number: anchorSlot, half_slot: 'A' },
        { slot_number: anchorSlot, half_slot: 'B' },
        { slot_number: s2, half_slot: 'A' },
        { slot_number: s2, half_slot: 'B' },
        { slot_number: s3, half_slot: 'A' },
        { slot_number: s3, half_slot: 'B' },
      ];
    }
    case 'quad_2p': {
      const s2 = Math.min(anchorSlot + step, max);
      return [
        { slot_number: anchorSlot, half_slot: 'B' },
        { slot_number: s2, half_slot: 'A' },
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
