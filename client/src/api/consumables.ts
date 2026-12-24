import { apiFetch } from './client';
import { Consumable, UpsertConsumablePayload } from '../types/consumable';

export function listConsumables(params?: {
  category?: string;
  low_stock?: boolean;
  asset_id?: string;
  maintenance_task_id?: string;
}): Promise<Consumable[]> {
  const qs = new URLSearchParams();
  if (params?.category) qs.set('category', params.category);
  if (params?.low_stock) qs.set('low_stock', '1');
  if (params?.asset_id) qs.set('asset_id', params.asset_id);
  if (params?.maintenance_task_id) qs.set('maintenance_task_id', params.maintenance_task_id);
  const query = qs.toString();
  return apiFetch<Consumable[]>(`/api/consumables${query ? `?${query}` : ''}`);
}

export function createConsumable(payload: UpsertConsumablePayload): Promise<Consumable> {
  return apiFetch<Consumable>('/api/consumables', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateConsumable(
  id: string,
  payload: UpsertConsumablePayload
): Promise<Consumable> {
  return apiFetch<Consumable>(`/api/consumables/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function adjustConsumable(id: string, delta: number): Promise<Consumable> {
  return apiFetch<Consumable>(`/api/consumables/${encodeURIComponent(id)}/adjust`, {
    method: 'POST',
    body: JSON.stringify({ delta }),
  });
}

export function deleteConsumable(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/consumables/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}
