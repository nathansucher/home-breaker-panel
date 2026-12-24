import { useCallback, useEffect, useRef, useState } from 'react';
import { BarChart3 } from 'lucide-react';
import { getSpendAnalytics } from '../../api/overview';
import { SpendAnalytics } from '../../types/overview';
import { formatCurrencyCents } from '../../utils/format';

export function SpendAnalyticsCard() {
  const [data, setData] = useState<SpendAnalytics | null>(null);
  const [selectedYear, setSelectedYear] = useState<string>('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const reqSeqRef = useRef(0);

  const load = useCallback(async (year?: string) => {
    const seq = ++reqSeqRef.current;
    setLoading(true);
    setError(null);
    try {
      const res = await getSpendAnalytics(year || undefined);
      if (seq !== reqSeqRef.current) return;
      setData(res);
    } catch {
      if (seq === reqSeqRef.current) {
        setError('Failed to load annual spend analytics.');
      }
    } finally {
      if (seq === reqSeqRef.current) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    void load(selectedYear);
  }, [load, selectedYear]);

  const maxMonthly = data
    ? Math.max(100, ...data.monthly.map((m) => m.total_cents))
    : 100;
  const maxCategory = data && data.by_category.length > 0
    ? Math.max(100, data.by_category[0].amount_cents)
    : 100;

  return (
    <section className="rounded-2xl border border-slate-200 bg-white p-5 dark:border-slate-800 dark:bg-slate-900">
      <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <BarChart3 className="h-4 w-4 text-amber-500" />
          <h2 className="text-sm font-semibold">Annual Home Spend</h2>
        </div>
        {data && data.available_years.length > 0 && (
          <select
            value={selectedYear || data.year}
            onChange={(e) => setSelectedYear(e.target.value)}
            aria-label="Spend analytics year"
            className="rounded-lg border border-slate-300 bg-white px-2.5 py-1 text-xs outline-none focus:border-amber-500 dark:border-slate-700 dark:bg-slate-950"
          >
            {data.available_years.map((yr) => (
              <option key={yr} value={yr}>
                {yr}
              </option>
            ))}
          </select>
        )}
      </div>

      {loading && !data ? (
        <p className="py-8 text-center text-xs text-slate-500">Loading spend breakdown...</p>
      ) : error || !data ? (
        <p className="text-xs text-red-500">{error ?? 'Unable to load spend analytics.'}</p>
      ) : (
        <div className="space-y-5">
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-5">
            <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950/60">
              <div className="text-[10px] font-medium uppercase tracking-wide text-slate-500">
                Total ({data.year})
              </div>
              <div className="mt-1 font-mono text-sm font-semibold">
                {formatCurrencyCents(data.total_cents)}
              </div>
            </div>
            <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950/60">
              <div className="flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-wide text-slate-500">
                <span className="h-2 w-2 rounded-sm bg-emerald-500" />
                Maintenance
              </div>
              <div className="mt-1 font-mono text-sm font-semibold">
                {formatCurrencyCents(data.maintenance_cents)}
              </div>
            </div>
            <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950/60">
              <div className="flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-wide text-slate-500">
                <span className="h-2 w-2 rounded-sm bg-amber-500" />
                Projects
              </div>
              <div className="mt-1 font-mono text-sm font-semibold">
                {formatCurrencyCents(data.project_cents)}
              </div>
            </div>
            <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950/60">
              <div className="flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-wide text-slate-500">
                <span className="h-2 w-2 rounded-sm bg-sky-500" />
                Assets
              </div>
              <div className="mt-1 font-mono text-sm font-semibold">
                {formatCurrencyCents(data.asset_cents)}
              </div>
            </div>
            <div className="rounded-xl bg-slate-50 p-3 dark:bg-slate-950/60">
              <div className="text-[10px] font-medium uppercase tracking-wide text-slate-500">
                Parts Stock
              </div>
              <div className="mt-1 font-mono text-sm font-semibold">
                {formatCurrencyCents(data.consumables_inventory_value_cents)}
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
            <div className="lg:col-span-2">
              <div className="mb-2 text-[11px] font-medium text-slate-500">
                Monthly Breakdown
              </div>
              <svg
                viewBox="0 0 600 180"
                className="h-44 w-full overflow-visible"
                role="img"
                aria-label={`Monthly spend stacked bar chart for ${data.year}`}
              >
                <line
                  x1="0"
                  y1="145"
                  x2="600"
                  y2="145"
                  className="stroke-slate-200 dark:stroke-slate-800"
                  strokeWidth="1"
                />
                {data.monthly.map((m, idx) => {
                  const slotW = 50;
                  const barW = 28;
                  const x = idx * slotW + (slotW - barW) / 2;
                  const chartH = 130;
                  const maintH = (m.maintenance_cents / maxMonthly) * chartH;
                  const projH = (m.project_cents / maxMonthly) * chartH;
                  const assetH = (m.asset_cents / maxMonthly) * chartH;
                  const yMaint = 145 - maintH;
                  const yProj = yMaint - projH;
                  const yAsset = yProj - assetH;
                  return (
                    <g key={m.month}>
                      <title>
                        {`${m.label} ${data.year}: ${formatCurrencyCents(m.total_cents)} (Maint ${formatCurrencyCents(m.maintenance_cents)}, Proj ${formatCurrencyCents(m.project_cents)}, Assets ${formatCurrencyCents(m.asset_cents)})`}
                      </title>
                      {maintH > 0 && (
                        <rect x={x} y={yMaint} width={barW} height={maintH} rx={2} className="fill-emerald-500" />
                      )}
                      {projH > 0 && (
                        <rect x={x} y={yProj} width={barW} height={projH} rx={2} className="fill-amber-500" />
                      )}
                      {assetH > 0 && (
                        <rect x={x} y={yAsset} width={barW} height={assetH} rx={2} className="fill-sky-500" />
                      )}
                      {m.total_cents === 0 && (
                        <rect
                          x={x}
                          y={143}
                          width={barW}
                          height={2}
                          className="fill-slate-200 dark:fill-slate-800"
                        />
                      )}
                      <text
                        x={idx * slotW + slotW / 2}
                        y={165}
                        textAnchor="middle"
                        className="fill-slate-500 text-[10px]"
                      >
                        {m.label}
                      </text>
                    </g>
                  );
                })}
              </svg>
            </div>

            <div>
              <div className="mb-2 text-[11px] font-medium text-slate-500">By Category</div>
              {data.by_category.length === 0 ? (
                <p className="py-6 text-xs text-slate-500">No recorded spend in {data.year}.</p>
              ) : (
                <div className="space-y-2.5">
                  {data.by_category.slice(0, 6).map((cat) => {
                    const pct = Math.max(4, Math.round((cat.amount_cents / maxCategory) * 100));
                    return (
                      <div key={cat.category} className="text-xs">
                        <div className="mb-1 flex justify-between">
                          <span className="capitalize text-slate-700 dark:text-slate-300">
                            {cat.category.replace(/_/g, ' ')}
                          </span>
                          <span className="font-mono text-[11px]">
                            {formatCurrencyCents(cat.amount_cents)}
                          </span>
                        </div>
                        <div className="h-2 rounded-full bg-slate-100 dark:bg-slate-800">
                          <div
                            className="h-2 rounded-full bg-amber-500"
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
