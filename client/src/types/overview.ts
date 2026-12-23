import { MaintenanceTask } from './maintenance';
import { ProjectSummary } from './project';

export interface OverviewAccessoryAlert {
  id: string;
  panel_id: string;
  panel_name: string;
  name: string;
  accessory_type: string;
  health_status: string;
  last_inspected_date: string | null;
}

export interface OverviewResponse {
  today: string;
  maintenance: {
    active_count: number;
    overdue_count: number;
    due_soon_count: number;
    overdue_tasks: MaintenanceTask[];
    upcoming_tasks: MaintenanceTask[];
  };
  projects: {
    active_count: number;
    total_budget_cents: number;
    total_spent_cents: number;
    active_projects: ProjectSummary[];
  };
  electrical: {
    panel_count: number;
    active_upgrade_count: number;
    replace_accessories: OverviewAccessoryAlert[];
  };
}
