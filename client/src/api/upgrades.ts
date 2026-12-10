import { apiFetch } from './client';
import { PanelAccessory } from '../types/panel';
import {
  CreateUpgradeInput,
  CutoverPreview,
  MappingAction,
  UpgradeDetail,
  UpgradeSummary,
} from '../types/upgrade';

export function listUpgrades(): Promise<UpgradeSummary[]> {
  return apiFetch<UpgradeSummary[]>('/api/upgrades');
}

export function getUpgrade(id: string): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>(`/api/upgrades/${encodeURIComponent(id)}`);
}

export function createUpgrade(payload: CreateUpgradeInput): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>('/api/upgrades', {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function updateUpgrade(
  id: string,
  payload: {
    name: string;
    status: 'draft' | 'ready' | 'cancelled';
    target_date: string | null;
    electrician_notes: string;
    checklist_json: string;
  }
): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>(`/api/upgrades/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(payload),
  });
}

export function deleteUpgrade(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(`/api/upgrades/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function upsertUpgradeMappings(
  id: string,
  mappings: {
    source_breaker_id: string;
    target_breaker_id: string | null;
    action: MappingAction;
    cutover_notes: string;
  }[]
): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>(`/api/upgrades/${encodeURIComponent(id)}/mappings`, {
    method: 'PUT',
    body: JSON.stringify({ mappings }),
  });
}

export function deleteSourceMapping(
  upgradeId: string,
  sourceBreakerId: string
): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>(
    `/api/upgrades/${encodeURIComponent(upgradeId)}/mappings/${encodeURIComponent(sourceBreakerId)}`,
    { method: 'DELETE' }
  );
}

export function upsertFixtureOverrides(
  id: string,
  overrides: { fixture_id: string; target_breaker_id: string | null }[]
): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>(
    `/api/upgrades/${encodeURIComponent(id)}/fixture-overrides`,
    {
      method: 'PUT',
      body: JSON.stringify({ overrides }),
    }
  );
}

export function carryOverAccessory(
  upgradeId: string,
  payload: { source_accessory_id: string; target_breaker_id: string | null }
): Promise<PanelAccessory> {
  return apiFetch<PanelAccessory>(
    `/api/upgrades/${encodeURIComponent(upgradeId)}/carry-over-accessory`,
    {
      method: 'POST',
      body: JSON.stringify(payload),
    }
  );
}

export function getCutoverPreview(id: string): Promise<CutoverPreview> {
  return apiFetch<CutoverPreview>(
    `/api/upgrades/${encodeURIComponent(id)}/cutover-preview`
  );
}

export function executeCutover(id: string): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>(`/api/upgrades/${encodeURIComponent(id)}/cutover`, {
    method: 'POST',
  });
}

export function revertCutover(id: string): Promise<UpgradeDetail> {
  return apiFetch<UpgradeDetail>(`/api/upgrades/${encodeURIComponent(id)}/revert`, {
    method: 'POST',
  });
}
