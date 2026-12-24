import { apiFetch } from './client';
import { OverviewResponse, SpendAnalytics } from '../types/overview';

export function getOverview(today?: string): Promise<OverviewResponse> {
  const query = today ? `?today=${encodeURIComponent(today)}` : '';
  return apiFetch<OverviewResponse>(`/api/overview${query}`);
}

export function getSpendAnalytics(year?: string): Promise<SpendAnalytics> {
  const query = year ? `?year=${encodeURIComponent(year)}` : '';
  return apiFetch<SpendAnalytics>(`/api/analytics/spend${query}`);
}
