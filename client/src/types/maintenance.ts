export type MaintenanceCategory =
  | 'hvac'
  | 'plumbing'
  | 'electrical'
  | 'exterior'
  | 'appliance'
  | 'safety'
  | 'yard'
  | 'general';

export type TaskPriority = 'low' | 'normal' | 'high';
export type MaintenanceStatus = 'active' | 'paused' | 'archived';
export type ScheduleType = 'interval' | 'seasonal' | 'one_time';
export type IntervalUnit = 'days' | 'weeks' | 'months' | 'years';
export type AnchorMode = 'completion' | 'schedule';

export interface MaintenanceTask {
  id: string;
  title: string;
  description: string;
  category: MaintenanceCategory;
  priority: TaskPriority;
  status: MaintenanceStatus;
  schedule_type: ScheduleType;
  interval_value: number | null;
  interval_unit: IntervalUnit | null;
  anchor_mode: AnchorMode;
  next_due_date: string | null;
  last_completed_at: string | null;
  estimated_minutes: number | null;
  estimated_cost_cents: number | null;
  consumables_notes: string;
  floor_id: string | null;
  floor_name: string | null;
  room_id: string | null;
  room_name: string | null;
  fixture_id: string | null;
  fixture_name: string | null;
  panel_id: string | null;
  panel_name: string | null;
  asset_id: string | null;
  asset_name: string | null;
  log_count: number;
  created_at: string;
  updated_at: string;
}

export interface MaintenanceLog {
  id: string;
  task_id: string;
  completed_at: string;
  performed_by: string;
  actual_cost_cents: number | null;
  duration_minutes: number | null;
  notes: string;
  photo_path: string | null;
  created_at: string;
}

export interface MaintenanceTaskDetail {
  task: MaintenanceTask;
  logs: MaintenanceLog[];
}

export interface CompleteMaintenanceResponse {
  task: MaintenanceTask;
  log: MaintenanceLog;
}

export interface MaintenanceTemplate {
  key: string;
  title: string;
  description: string;
  category: MaintenanceCategory;
  priority: TaskPriority;
  schedule_type: ScheduleType;
  interval_value: number;
  interval_unit: IntervalUnit;
  estimated_minutes: number;
  consumables_notes: string;
}

export interface UpsertMaintenanceTaskPayload {
  title: string;
  description: string;
  category: MaintenanceCategory;
  priority: TaskPriority;
  status: MaintenanceStatus;
  schedule_type: ScheduleType;
  interval_value: number | null;
  interval_unit: IntervalUnit | null;
  anchor_mode: AnchorMode;
  next_due_date: string | null;
  estimated_minutes: number | null;
  estimated_cost_cents: number | null;
  consumables_notes: string;
  floor_id: string | null;
  room_id: string | null;
  fixture_id: string | null;
  panel_id: string | null;
  asset_id?: string | null;
}

export interface CompleteMaintenancePayload {
  completed_at?: string | null;
  performed_by?: string;
  actual_cost_cents?: number | null;
  duration_minutes?: number | null;
  notes?: string;
}

export const MAINTENANCE_CATEGORY_LABELS: Record<MaintenanceCategory, string> = {
  hvac: 'HVAC',
  plumbing: 'Plumbing',
  electrical: 'Electrical',
  exterior: 'Exterior',
  appliance: 'Appliance',
  safety: 'Safety',
  yard: 'Yard',
  general: 'General',
};
