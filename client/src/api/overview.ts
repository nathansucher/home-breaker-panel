import { apiFetch } from './client';
import { OverviewResponse } from '../types/overview';

export function getOverview(today?: string): Promise<OverviewResponse> {
  const query = today ? `?today=${encodeURIComponent(today)}` : '';
  return apiFetch<OverviewResponse>(`/api/overview${query}`);
}
