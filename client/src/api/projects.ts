import { apiFetch } from './client';
import {
  PhotoStage,
  ProjectDetail,
  ProjectExpense,
  ProjectPhoto,
  ProjectSummary,
  ProjectTask,
  UpsertProjectExpensePayload,
  UpsertProjectPayload,
  UpsertProjectTaskPayload,
} from '../types/project';

export function listProjects(params?: {
  status?: string;
  category?: string;
  room_id?: string;
}): Promise<ProjectSummary[]> {
  const qs = new URLSearchParams();
  if (params?.status) qs.set('status', params.status);
  if (params?.category) qs.set('category', params.category);
  if (params?.room_id) qs.set('room_id', params.room_id);
  const query = qs.toString();
  return apiFetch<ProjectSummary[]>(`/api/projects${query ? `?${query}` : ''}`);
}

export function getProject(id: string): Promise<ProjectDetail> {
  return apiFetch<ProjectDetail>(`/api/projects/${id}`);
}

export function createProject(payload: UpsertProjectPayload): Promise<ProjectSummary> {
  return apiFetch<ProjectSummary>('/api/projects', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateProject(
  id: string,
  payload: UpsertProjectPayload
): Promise<ProjectSummary> {
  return apiFetch<ProjectSummary>(`/api/projects/${id}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteProject(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/projects/${id}`, {
    method: 'DELETE',
  });
}

export function createProjectTask(
  projectId: string,
  payload: UpsertProjectTaskPayload
): Promise<ProjectTask> {
  return apiFetch<ProjectTask>(`/api/projects/${projectId}/tasks`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateProjectTask(
  taskId: string,
  payload: UpsertProjectTaskPayload
): Promise<ProjectTask> {
  return apiFetch<ProjectTask>(`/api/project-tasks/${taskId}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteProjectTask(taskId: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/project-tasks/${taskId}`, {
    method: 'DELETE',
  });
}

export function createProjectExpense(
  projectId: string,
  payload: UpsertProjectExpensePayload
): Promise<ProjectExpense> {
  return apiFetch<ProjectExpense>(`/api/projects/${projectId}/expenses`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateProjectExpense(
  expenseId: string,
  payload: UpsertProjectExpensePayload
): Promise<ProjectExpense> {
  return apiFetch<ProjectExpense>(`/api/project-expenses/${expenseId}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteProjectExpense(expenseId: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/project-expenses/${expenseId}`, {
    method: 'DELETE',
  });
}

export function uploadProjectPhoto(
  projectId: string,
  file: File,
  stage: PhotoStage,
  caption: string,
  takenAt?: string | null
): Promise<ProjectPhoto> {
  const form = new FormData();
  form.append('file', file);
  form.append('stage', stage);
  form.append('caption', caption);
  if (takenAt) form.append('taken_at', takenAt);
  return apiFetch<ProjectPhoto>(`/api/projects/${projectId}/photos`, {
    method: 'POST',
    body: form,
  });
}

export function deleteProjectPhoto(photoId: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/project-photos/${photoId}`, {
    method: 'DELETE',
  });
}
