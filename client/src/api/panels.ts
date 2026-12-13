import { apiFetch } from './client';
import {
  Breaker,
  BreakerLoadsResponse,
  PanelAccessory,
  PanelDetail,
  PanelStatus,
  PanelSummary,
  UpsertAccessoryInput,
  UpsertBreakerInput,
  UpsertPanelInput,
} from '../types/panel';

export function listPanels(status: PanelStatus | 'all' = 'active'): Promise<PanelSummary[]> {
  return apiFetch<PanelSummary[]>(`/api/panels?status=${encodeURIComponent(status)}`);
}

export function getPanel(id: string): Promise<PanelDetail> {
  return apiFetch<PanelDetail>(`/api/panels/${encodeURIComponent(id)}`);
}

export function createPanel(payload: UpsertPanelInput): Promise<PanelDetail> {
  return apiFetch<PanelDetail>('/api/panels', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updatePanel(id: string, payload: UpsertPanelInput): Promise<PanelDetail> {
  return apiFetch<PanelDetail>(`/api/panels/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deletePanel(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/panels/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function uploadPanelPhoto(id: string, file: File): Promise<PanelDetail> {
  const form = new FormData();
  form.append('file', file);
  return apiFetch<PanelDetail>(`/api/panels/${encodeURIComponent(id)}/photo`, {
    method: 'POST',
    body: form,
  });
}

export function deletePanelPhoto(id: string): Promise<PanelDetail> {
  return apiFetch<PanelDetail>(`/api/panels/${encodeURIComponent(id)}/photo`, {
    method: 'DELETE',
  });
}

export function createBreaker(panelId: string, payload: UpsertBreakerInput): Promise<Breaker> {
  return apiFetch<Breaker>(`/api/panels/${encodeURIComponent(panelId)}/breakers`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateBreaker(id: string, payload: UpsertBreakerInput): Promise<Breaker> {
  return apiFetch<Breaker>(`/api/breakers/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteBreaker(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/breakers/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function getBreakerLoads(breakerId: string): Promise<BreakerLoadsResponse> {
  return apiFetch<BreakerLoadsResponse>(
    `/api/breakers/${encodeURIComponent(breakerId)}/loads`
  );
}

export function createAccessory(
  panelId: string,
  payload: UpsertAccessoryInput
): Promise<PanelAccessory> {
  return apiFetch<PanelAccessory>(
    `/api/panels/${encodeURIComponent(panelId)}/accessories`,
    {
      method: 'POST',
      body: JSON.stringify(payload),
    }
  );
}

export function updateAccessory(
  id: string,
  payload: UpsertAccessoryInput
): Promise<PanelAccessory> {
  return apiFetch<PanelAccessory>(`/api/accessories/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteAccessory(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/accessories/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}
