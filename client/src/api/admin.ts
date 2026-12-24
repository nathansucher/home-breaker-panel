import { apiFetch } from './client';

export type UserRole = 'admin' | 'member' | 'viewer';

export interface HouseholdUser {
  id: string;
  username: string;
  role: UserRole;
  is_active: boolean;
  is_owner: boolean;
  created_at: string;
  updated_at: string;
}

export type NotificationChannelType = 'ntfy' | 'pushover' | 'discord' | 'slack' | 'webhook';

export interface NotificationChannel {
  id: string;
  name: string;
  channel_type: NotificationChannelType;
  endpoint_url: string;
  has_auth_token: boolean;
  has_user_key: boolean;
  is_enabled: boolean;
  notify_overdue: boolean;
  notify_due_soon_days: number;
  notify_warranty_days: number;
  notify_low_stock: boolean;
  digest_interval_hours: number;
  last_sent_at: string | null;
  last_status: string;
  last_error: string;
  created_at: string;
  updated_at: string;
}

export interface UpsertNotificationChannelPayload {
  name: string;
  channel_type: NotificationChannelType;
  endpoint_url: string;
  auth_token: string;
  clear_auth_token?: boolean;
  user_key: string;
  clear_user_key?: boolean;
  is_enabled: boolean;
  notify_overdue: boolean;
  notify_due_soon_days: number;
  notify_warranty_days: number;
  notify_low_stock: boolean;
  digest_interval_hours: number;
}

export interface DigestRunSummary {
  channels_checked: number;
  channels_sent: number;
  channels_skipped: number;
  channels_failed: number;
}

export type ShareScope = 'emergency' | 'contractor';

export interface ShareLink {
  id: string;
  label: string;
  scope: ShareScope;
  expires_at: string | null;
  revoked_at: string | null;
  last_used_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface PublicShareData {
  label: string;
  scope: ShareScope;
  expires_at: string | null;
  shutoff_pins: {
    id: string;
    name: string;
    floor_name: string;
    room_name: string | null;
    system_layer: string;
    pin_type: string;
    notes: string;
  }[];
  main_panels: {
    id: string;
    name: string;
    location: string;
    panel_role: string;
    main_amperage: number | null;
    voltage: string;
  }[];
  emergency_vendors: {
    id: string;
    name: string;
    trade: string;
    phone: string;
    email: string;
    license_number: string;
  }[];
  panels: {
    id: string;
    name: string;
    location: string;
    panel_role: string;
    main_amperage: number | null;
    voltage: string;
    breakers: {
      label: string;
      slots_summary: string;
      amperage: number | null;
      poles: number;
      category: string;
      protection_type: string;
      is_generator_backed: boolean;
      is_on: boolean;
    }[];
  }[];
}

export function listUsers(): Promise<HouseholdUser[]> {
  return apiFetch<HouseholdUser[]>('/api/users');
}

export function createUser(payload: {
  username: string;
  password: string;
  role: UserRole;
}): Promise<HouseholdUser> {
  return apiFetch<HouseholdUser>('/api/users', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateUser(
  id: string,
  payload: { role?: UserRole; is_active?: boolean; password?: string }
): Promise<HouseholdUser> {
  return apiFetch<HouseholdUser>(`/api/users/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteUser(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/users/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function listNotificationChannels(): Promise<NotificationChannel[]> {
  return apiFetch<NotificationChannel[]>('/api/notifications/channels');
}

export function createNotificationChannel(
  payload: UpsertNotificationChannelPayload
): Promise<NotificationChannel> {
  return apiFetch<NotificationChannel>('/api/notifications/channels', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateNotificationChannel(
  id: string,
  payload: UpsertNotificationChannelPayload
): Promise<NotificationChannel> {
  return apiFetch<NotificationChannel>(
    `/api/notifications/channels/${encodeURIComponent(id)}`,
    {
      method: 'PUT',
      body: JSON.stringify(payload),
    }
  );
}

export function deleteNotificationChannel(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(
    `/api/notifications/channels/${encodeURIComponent(id)}`,
    {
      method: 'DELETE',
    }
  );
}

export function testNotificationChannel(id: string): Promise<NotificationChannel> {
  return apiFetch<NotificationChannel>(
    `/api/notifications/channels/${encodeURIComponent(id)}/test`,
    { method: 'POST' }
  );
}

export function runDigestNow(): Promise<DigestRunSummary> {
  return apiFetch<DigestRunSummary>('/api/notifications/run-digest', {
    method: 'POST',
  });
}

export function listShareLinks(): Promise<ShareLink[]> {
  return apiFetch<ShareLink[]>('/api/share-links');
}

export function createShareLink(payload: {
  label: string;
  scope: ShareScope;
  expires_in_days: number | null;
}): Promise<{ link: ShareLink; token: string }> {
  return apiFetch<{ link: ShareLink; token: string }>('/api/share-links', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function deleteShareLink(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/share-links/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function getPublicShare(token: string): Promise<PublicShareData> {
  return apiFetch<PublicShareData>(`/api/public/share/${encodeURIComponent(token)}`);
}
