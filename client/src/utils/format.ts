export function todayIsoDate(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

export function formatCurrencyCents(cents: number | null | undefined): string {
  if (cents == null) return '—';
  return new Intl.NumberFormat(undefined, {
    style: 'currency',
    currency: 'USD',
    maximumFractionDigits: cents % 100 === 0 ? 0 : 2,
  }).format(cents / 100);
}

export function parseCurrencyToCents(raw: string): number | null {
  const trimmed = raw.trim().replace(/[$,]/g, '');
  if (!trimmed) return null;
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed < 0) return null;
  return Math.round(parsed * 100);
}

export function formatDueBadge(
  dueDate: string | null,
  status: string,
  today: string = todayIsoDate()
): { label: string; tone: 'overdue' | 'soon' | 'ok' | 'none' } {
  if (status !== 'active' || !dueDate) {
    return { label: dueDate ?? 'Unscheduled', tone: 'none' };
  }
  const due = new Date(`${dueDate}T00:00:00`);
  const now = new Date(`${today}T00:00:00`);
  const diffDays = Math.round((due.getTime() - now.getTime()) / (1000 * 60 * 60 * 24));
  if (diffDays < 0) {
    const abs = Math.abs(diffDays);
    return { label: `${abs}d overdue`, tone: 'overdue' };
  }
  if (diffDays === 0) return { label: 'Due today', tone: 'soon' };
  if (diffDays <= 14) return { label: `Due in ${diffDays}d`, tone: 'soon' };
  return { label: dueDate, tone: 'ok' };
}

export function formatIntervalLabel(
  scheduleType: string,
  value: number | null,
  unit: string | null
): string {
  if (scheduleType === 'one_time') return 'One-time';
  if (!value || !unit) return scheduleType;
  const singular = unit.endsWith('s') && value === 1 ? unit.slice(0, -1) : unit;
  const base = `Every ${value} ${singular}`;
  return scheduleType === 'seasonal' ? `${base} (seasonal)` : base;
}
