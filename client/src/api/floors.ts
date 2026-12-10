import { apiFetch } from './client';
import {
  Fixture,
  FloorDetail,
  FloorSummary,
  Room,
  UpsertFixtureInput,
  UpsertFloorInput,
  UpsertRoomInput,
} from '../types/floor';

export function listFloors(): Promise<FloorSummary[]> {
  return apiFetch<FloorSummary[]>('/api/floors');
}

export function getFloor(id: string): Promise<FloorDetail> {
  return apiFetch<FloorDetail>(`/api/floors/${encodeURIComponent(id)}`);
}

export function createFloor(payload: UpsertFloorInput): Promise<FloorDetail> {
  return apiFetch<FloorDetail>('/api/floors', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateFloor(id: string, payload: UpsertFloorInput): Promise<FloorDetail> {
  return apiFetch<FloorDetail>(`/api/floors/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteFloor(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/floors/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function uploadFloorBackground(id: string, file: File): Promise<FloorDetail> {
  const form = new FormData();
  form.append('file', file);
  return apiFetch<FloorDetail>(`/api/floors/${encodeURIComponent(id)}/background`, {
    method: 'POST',
    body: form,
  });
}

export function deleteFloorBackground(id: string): Promise<FloorDetail> {
  return apiFetch<FloorDetail>(`/api/floors/${encodeURIComponent(id)}/background`, {
    method: 'DELETE',
  });
}

export function createRoom(floorId: string, payload: UpsertRoomInput): Promise<Room> {
  return apiFetch<Room>(`/api/floors/${encodeURIComponent(floorId)}/rooms`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateRoom(id: string, payload: UpsertRoomInput): Promise<Room> {
  return apiFetch<Room>(`/api/rooms/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteRoom(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/rooms/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function createFixture(
  floorId: string,
  payload: UpsertFixtureInput
): Promise<Fixture> {
  return apiFetch<Fixture>(`/api/floors/${encodeURIComponent(floorId)}/fixtures`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateFixture(
  id: string,
  payload: UpsertFixtureInput
): Promise<Fixture> {
  return apiFetch<Fixture>(`/api/fixtures/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteFixture(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/fixtures/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}
