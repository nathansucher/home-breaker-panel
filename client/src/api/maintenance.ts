import { ApiError, apiFetch } from './client';
import {
  CompleteMaintenancePayload,
  CompleteMaintenanceResponse,
  MaintenanceLog,
  MaintenanceTask,
  MaintenanceTaskDetail,
  MaintenanceTemplate,
  UpsertMaintenanceTaskPayload,
} from '../types/maintenance';

export function listMaintenanceTasks(params?: {
  status?: string;
  category?: string;
  room_id?: string;
  panel_id?: string;
}): Promise<MaintenanceTask[]> {
  const qs = new URLSearchParams();
  if (params?.status) qs.set('status', params.status);
  if (params?.category) qs.set('category', params.category);
  if (params?.room_id) qs.set('room_id', params.room_id);
  if (params?.panel_id) qs.set('panel_id', params.panel_id);
  const query = qs.toString();
  return apiFetch<MaintenanceTask[]>(`/api/maintenance/tasks${query ? `?${query}` : ''}`);
}

export function getMaintenanceTask(id: string): Promise<MaintenanceTaskDetail> {
  return apiFetch<MaintenanceTaskDetail>(`/api/maintenance/tasks/${id}`);
}

export function createMaintenanceTask(
  payload: UpsertMaintenanceTaskPayload
): Promise<MaintenanceTask> {
  return apiFetch<MaintenanceTask>('/api/maintenance/tasks', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateMaintenanceTask(
  id: string,
  payload: UpsertMaintenanceTaskPayload
): Promise<MaintenanceTask> {
  return apiFetch<MaintenanceTask>(`/api/maintenance/tasks/${id}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteMaintenanceTask(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/maintenance/tasks/${id}`, {
    method: 'DELETE',
  });
}

export function completeMaintenanceTask(
  id: string,
  payload: CompleteMaintenancePayload
): Promise<CompleteMaintenanceResponse> {
  return apiFetch<CompleteMaintenanceResponse>(`/api/maintenance/tasks/${id}/complete`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function uploadMaintenanceLogPhoto(logId: string, file: File): Promise<MaintenanceLog> {
  const form = new FormData();
  form.append('file', file);
  return apiFetch<MaintenanceLog>(`/api/maintenance/logs/${logId}/photo`, {
    method: 'POST',
    body: form,
  });
}

export function deleteMaintenanceLog(logId: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/maintenance/logs/${logId}`, {
    method: 'DELETE',
  });
}

export function listMaintenanceTemplates(): Promise<MaintenanceTemplate[]> {
  return apiFetch<MaintenanceTemplate[]>('/api/maintenance/templates');
}

export async function downloadMaintenanceCalendar(): Promise<void> {
  const response = await fetch('/api/maintenance/calendar.ics', {
    method: 'GET',
    headers: { 'X-Requested-With': 'fetch' },
    credentials: 'same-origin',
  });
  if (!response.ok) {
    throw new ApiError(response.status, `Calendar export failed (${response.status})`);
  }
  const blob = await response.blob();
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = 'home-ops-maintenance.ics';
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}
