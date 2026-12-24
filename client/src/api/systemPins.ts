import { apiFetch } from './client';
import {
  EmergencySheet,
  SystemPin,
  TimelineEvent,
  UpsertSystemPinPayload,
} from '../types/systemPin';

export function listSystemPins(params?: {
  floor_id?: string;
  system_layer?: string;
  emergency_only?: boolean;
}): Promise<SystemPin[]> {
  const qs = new URLSearchParams();
  if (params?.floor_id) qs.set('floor_id', params.floor_id);
  if (params?.system_layer) qs.set('system_layer', params.system_layer);
  if (params?.emergency_only) qs.set('emergency_only', '1');
  const query = qs.toString();
  return apiFetch<SystemPin[]>(`/api/system-pins${query ? `?${query}` : ''}`);
}

export function getSystemPin(id: string): Promise<SystemPin> {
  return apiFetch<SystemPin>(`/api/system-pins/${encodeURIComponent(id)}`);
}

export function createSystemPin(
  floorId: string,
  payload: UpsertSystemPinPayload
): Promise<SystemPin> {
  return apiFetch<SystemPin>(`/api/floors/${encodeURIComponent(floorId)}/system-pins`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateSystemPin(
  id: string,
  payload: UpsertSystemPinPayload
): Promise<SystemPin> {
  return apiFetch<SystemPin>(`/api/system-pins/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteSystemPin(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/system-pins/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function uploadSystemPinPhoto(id: string, file: File): Promise<SystemPin> {
  const form = new FormData();
  form.append('file', file);
  return apiFetch<SystemPin>(`/api/system-pins/${encodeURIComponent(id)}/photo`, {
    method: 'POST',
    body: form,
  });
}

export function deleteSystemPinPhoto(id: string): Promise<SystemPin> {
  return apiFetch<SystemPin>(`/api/system-pins/${encodeURIComponent(id)}/photo`, {
    method: 'DELETE',
  });
}

export function getEmergencySheet(): Promise<EmergencySheet> {
  return apiFetch<EmergencySheet>('/api/emergency-sheet');
}

export function getTimeline(params?: {
  event_type?: string;
  year?: string;
}): Promise<TimelineEvent[]> {
  const qs = new URLSearchParams();
  if (params?.event_type) qs.set('event_type', params.event_type);
  if (params?.year) qs.set('year', params.year);
  const query = qs.toString();
  return apiFetch<TimelineEvent[]>(`/api/timeline${query ? `?${query}` : ''}`);
}
