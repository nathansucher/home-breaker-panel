export type ConsumableCategory =
  | 'hvac_filter'
  | 'light_bulb'
  | 'battery'
  | 'water_filter'
  | 'salt_chemical'
  | 'belt_part'
  | 'other';

export interface Consumable {
  id: string;
  name: string;
  category: ConsumableCategory;
  part_spec: string;
  brand: string;
  quantity_on_hand: number;
  reorder_threshold: number;
  is_low_stock: boolean;
  unit_cost_cents: number | null;
  purchase_url: string;
  asset_id: string | null;
  asset_name: string | null;
  maintenance_task_id: string | null;
  maintenance_task_title: string | null;
  room_id: string | null;
  room_name: string | null;
  last_restocked_at: string | null;
  notes: string;
  created_at: string;
  updated_at: string;
}

export interface UpsertConsumablePayload {
  name: string;
  category: ConsumableCategory;
  part_spec: string;
  brand: string;
  quantity_on_hand: number;
  reorder_threshold: number;
  unit_cost_cents: number | null;
  purchase_url: string;
  asset_id: string | null;
  maintenance_task_id: string | null;
  room_id: string | null;
  notes: string;
}

export const CONSUMABLE_CATEGORY_LABELS: Record<ConsumableCategory, string> = {
  hvac_filter: 'HVAC Filter',
  light_bulb: 'Light Bulb',
  battery: 'Battery',
  water_filter: 'Water Filter',
  salt_chemical: 'Salt / Chemical',
  belt_part: 'Belt / Part',
  other: 'Other',
};
