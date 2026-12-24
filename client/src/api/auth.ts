import { apiFetch } from './client';

export interface HealthStatus {
  status: string;
}

export interface AuthStatus {
  initialized: boolean;
  authenticated: boolean;
  username: string | null;
  role: 'admin' | 'member' | 'viewer' | null;
  is_owner?: boolean;
  version: string | null;
}

export interface AuthUserResponse {
  authenticated: boolean;
  username: string;
  role: 'admin' | 'member' | 'viewer';
}

export function getHealth(): Promise<HealthStatus> {
  return apiFetch<HealthStatus>('/api/health');
}

export function getAuthStatus(): Promise<AuthStatus> {
  return apiFetch<AuthStatus>('/api/auth/status');
}

export function setupAccount(payload: {
  username: string;
  password: string;
  remember_me: boolean;
}): Promise<AuthUserResponse> {
  return apiFetch<AuthUserResponse>('/api/auth/setup', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function login(payload: {
  username: string;
  password: string;
  remember_me: boolean;
}): Promise<AuthUserResponse> {
  return apiFetch<AuthUserResponse>('/api/auth/login', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function logout(): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>('/api/auth/logout', {
    method: 'POST',
  });
}

export function changePassword(payload: {
  current_password: string;
  new_password: string;
}): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>('/api/auth/password', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}
