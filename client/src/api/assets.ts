import { apiFetch } from './client';
import {
  Asset,
  DocumentType,
  HomeDocument,
  RoomSpec,
  UpdateDocumentPayload,
  UpsertAssetPayload,
  UpsertRoomSpecPayload,
  UpsertVendorPayload,
  Vendor,
} from '../types/asset';

export function listAssets(params?: {
  category?: string;
  status?: string;
  room_id?: string;
  panel_id?: string;
}): Promise<Asset[]> {
  const qs = new URLSearchParams();
  if (params?.category) qs.set('category', params.category);
  if (params?.status) qs.set('status', params.status);
  if (params?.room_id) qs.set('room_id', params.room_id);
  if (params?.panel_id) qs.set('panel_id', params.panel_id);
  const query = qs.toString();
  return apiFetch<Asset[]>(`/api/assets${query ? `?${query}` : ''}`);
}

export function getAsset(id: string): Promise<Asset> {
  return apiFetch<Asset>(`/api/assets/${id}`);
}

export function createAsset(payload: UpsertAssetPayload): Promise<Asset> {
  return apiFetch<Asset>('/api/assets', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateAsset(id: string, payload: UpsertAssetPayload): Promise<Asset> {
  return apiFetch<Asset>(`/api/assets/${id}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteAsset(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/assets/${id}`, {
    method: 'DELETE',
  });
}

export function uploadAssetPhoto(id: string, file: File): Promise<Asset> {
  const form = new FormData();
  form.append('file', file);
  return apiFetch<Asset>(`/api/assets/${id}/photo`, {
    method: 'POST',
    body: form,
  });
}

export function deleteAssetPhoto(id: string): Promise<Asset> {
  return apiFetch<Asset>(`/api/assets/${id}/photo`, {
    method: 'DELETE',
  });
}

export function listRoomSpecs(params?: {
  room_id?: string;
  spec_type?: string;
}): Promise<RoomSpec[]> {
  const qs = new URLSearchParams();
  if (params?.room_id) qs.set('room_id', params.room_id);
  if (params?.spec_type) qs.set('spec_type', params.spec_type);
  const query = qs.toString();
  return apiFetch<RoomSpec[]>(`/api/room-specs${query ? `?${query}` : ''}`);
}

export function createRoomSpec(payload: UpsertRoomSpecPayload): Promise<RoomSpec> {
  return apiFetch<RoomSpec>('/api/room-specs', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateRoomSpec(
  id: string,
  payload: UpsertRoomSpecPayload
): Promise<RoomSpec> {
  return apiFetch<RoomSpec>(`/api/room-specs/${id}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteRoomSpec(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/room-specs/${id}`, {
    method: 'DELETE',
  });
}

export function listVendors(trade?: string): Promise<Vendor[]> {
  const qs = trade ? `?trade=${encodeURIComponent(trade)}` : '';
  return apiFetch<Vendor[]>(`/api/vendors${qs}`);
}

export function createVendor(payload: UpsertVendorPayload): Promise<Vendor> {
  return apiFetch<Vendor>('/api/vendors', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateVendor(id: string, payload: UpsertVendorPayload): Promise<Vendor> {
  return apiFetch<Vendor>(`/api/vendors/${id}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteVendor(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/vendors/${id}`, {
    method: 'DELETE',
  });
}

export function listDocuments(params?: {
  doc_type?: string;
  asset_id?: string;
  project_id?: string;
  room_id?: string;
  panel_id?: string;
  vendor_id?: string;
}): Promise<HomeDocument[]> {
  const qs = new URLSearchParams();
  if (params?.doc_type) qs.set('doc_type', params.doc_type);
  if (params?.asset_id) qs.set('asset_id', params.asset_id);
  if (params?.project_id) qs.set('project_id', params.project_id);
  if (params?.room_id) qs.set('room_id', params.room_id);
  if (params?.panel_id) qs.set('panel_id', params.panel_id);
  if (params?.vendor_id) qs.set('vendor_id', params.vendor_id);
  const query = qs.toString();
  return apiFetch<HomeDocument[]>(`/api/documents${query ? `?${query}` : ''}`);
}

export function uploadDocument(input: {
  file: File;
  title: string;
  doc_type: DocumentType;
  asset_id?: string | null;
  project_id?: string | null;
  room_id?: string | null;
  panel_id?: string | null;
  vendor_id?: string | null;
  notes?: string;
}): Promise<HomeDocument> {
  const form = new FormData();
  form.append('file', input.file);
  if (input.title.trim()) form.append('title', input.title.trim());
  form.append('doc_type', input.doc_type);
  if (input.asset_id) form.append('asset_id', input.asset_id);
  if (input.project_id) form.append('project_id', input.project_id);
  if (input.room_id) form.append('room_id', input.room_id);
  if (input.panel_id) form.append('panel_id', input.panel_id);
  if (input.vendor_id) form.append('vendor_id', input.vendor_id);
  if (input.notes?.trim()) form.append('notes', input.notes.trim());
  return apiFetch<HomeDocument>('/api/documents', {
    method: 'POST',
    body: form,
  });
}

export function updateDocument(
  id: string,
  payload: UpdateDocumentPayload
): Promise<HomeDocument> {
  return apiFetch<HomeDocument>(`/api/documents/${id}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteDocument(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/documents/${id}`, {
    method: 'DELETE',
  });
}

export function documentDownloadUrl(id: string, inline = false): string {
  return `/api/documents/${id}/download${inline ? '?inline=1' : ''}`;
}
