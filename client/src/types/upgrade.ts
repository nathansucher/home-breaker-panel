import { PanelAccessory, PanelDetail, UpsertPanelInput } from './panel';

export type UpgradeStatus = 'draft' | 'ready' | 'completed' | 'cancelled';
export type MappingAction = 'move' | 'split' | 'merge' | 'retire';

export interface UpgradeSummary {
  id: string;
  name: string;
  source_panel_id: string;
  source_panel_name: string;
  target_panel_id: string;
  target_panel_name: string;
  status: UpgradeStatus;
  target_date: string | null;
  total_source_breakers: number;
  mapped_source_breakers: number;
  unmapped_source_breakers: number;
  completed_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface UpgradeMapping {
  id: string;
  upgrade_id: string;
  source_breaker_id: string;
  target_breaker_id: string | null;
  action: MappingAction;
  cutover_notes: string;
  created_at: string;
}

export interface UpgradeWarning {
  severity: 'warning' | 'info' | string;
  code: string;
  source_breaker_id: string | null;
  target_breaker_id: string | null;
  message: string;
}

export interface BomBreakerGroup {
  poles: number;
  amperage: number | null;
  protection_type: string;
  device_role: string;
  quantity: number;
  labels: string[];
}

export interface BomDto {
  target_panel_name: string;
  target_manufacturer: string;
  target_model_number: string;
  main_amperage: number | null;
  total_slots: number;
  plug_on_neutral: boolean;
  breaker_groups: BomBreakerGroup[];
  filler_plate_count: number;
  spare_breaker_count: number;
  new_accessories: PanelAccessory[];
  carried_over_accessories: PanelAccessory[];
}

export interface SplitFixtureItem {
  fixture_id: string;
  fixture_name: string;
  floor_name: string;
  room_name: string | null;
  source_breaker_id: string;
  source_breaker_label: string;
  candidate_target_breaker_ids: string[];
  assigned_target_breaker_id: string | null;
  is_explicitly_set: boolean;
}

export interface CutoverImpact {
  fixtures_remapped: number;
  fixtures_unassigned: number;
  panel_pins_remapped: number;
  upstream_feeders_remapped: number;
  downstream_subpanels_transferred: number;
  sibling_drafts_cancelled: number;
}

export interface CutoverPreview {
  upgrade_id: string;
  can_cutover: boolean;
  blocking_errors: string[];
  warnings: UpgradeWarning[];
  impact: CutoverImpact;
}

export interface UpgradeDetail {
  id: string;
  name: string;
  status: UpgradeStatus;
  target_date: string | null;
  electrician_notes: string;
  checklist_json: string;
  has_revert_snapshot: boolean;
  completed_at: string | null;
  source_panel: PanelDetail;
  target_panel: PanelDetail;
  mappings: UpgradeMapping[];
  unmapped_source_breaker_ids: string[];
  split_fixtures: SplitFixtureItem[];
  warnings: UpgradeWarning[];
  bom: BomDto;
  created_at: string;
  updated_at: string;
}

export interface NecChecklist {
  spd_230_67: boolean;
  ext_disconnect_230_85: boolean;
  grounding_rods: boolean;
  permit_pulled: boolean;
}

export interface CreateUpgradeInput {
  name: string;
  source_panel_id: string;
  target_date: string | null;
  electrician_notes: string;
  checklist_json: string;
  target_panel: UpsertPanelInput;
}
