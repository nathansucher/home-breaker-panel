import { Vendor } from './asset';

export type SystemLayer = 'plumbing' | 'hvac' | 'network' | 'safety';

export type SystemPinType =
  | 'water_shutoff'
  | 'water_valve'
  | 'water_heater'
  | 'sump_pump'
  | 'hose_bib'
  | 'cleanout'
  | 'gas_shutoff'
  | 'furnace'
  | 'ac_condenser'
  | 'thermostat'
  | 'air_return'
  | 'network_rack'
  | 'access_point'
  | 'ethernet_drop'
  | 'camera'
  | 'fiber_coax_entry'
  | 'fire_extinguisher'
  | 'first_aid'
  | 'radon_fan'
  | 'egress'
  | 'other';

export interface SystemPin {
  id: string;
  floor_id: string;
  floor_name: string;
  room_id: string | null;
  room_name: string | null;
  asset_id: string | null;
  asset_name: string | null;
  system_layer: SystemLayer;
  pin_type: SystemPinType;
  name: string;
  x: number;
  y: number;
  is_emergency_shutoff: boolean;
  photo_path: string | null;
  notes: string;
  created_at: string;
  updated_at: string;
}

export interface UpsertSystemPinPayload {
  room_id: string | null;
  asset_id: string | null;
  system_layer: SystemLayer;
  pin_type: SystemPinType;
  name: string;
  x: number;
  y: number;
  is_emergency_shutoff: boolean;
  notes: string;
  auto_resolve_room?: boolean;
}

export interface EmergencyPanel {
  id: string;
  name: string;
  location: string;
  panel_role: string;
  main_amperage: number | null;
  voltage: string;
  photo_path: string | null;
}

export interface EmergencySheet {
  shutoff_pins: SystemPin[];
  main_panels: EmergencyPanel[];
  emergency_vendors: Vendor[];
}

export type TimelineEventType = 'maintenance' | 'project' | 'upgrade' | 'asset' | 'document';

export interface TimelineEvent {
  id: string;
  event_type: TimelineEventType;
  date: string;
  title: string;
  subtitle: string;
  cost_cents: number | null;
  target_kind: 'task' | 'project' | 'panel' | 'asset' | 'documents';
  target_id: string;
}

export const SYSTEM_LAYER_META: Record<
  SystemLayer,
  { label: string; color: string; bgClass: string; textClass: string }
> = {
  plumbing: {
    label: 'Plumbing',
    color: '#2563eb',
    bgClass: 'bg-blue-500/15',
    textClass: 'text-blue-700 dark:text-blue-400',
  },
  hvac: {
    label: 'HVAC & Gas',
    color: '#ea580c',
    bgClass: 'bg-orange-500/15',
    textClass: 'text-orange-700 dark:text-orange-400',
  },
  network: {
    label: 'Network',
    color: '#7c3aed',
    bgClass: 'bg-violet-500/15',
    textClass: 'text-violet-700 dark:text-violet-400',
  },
  safety: {
    label: 'Safety',
    color: '#dc2626',
    bgClass: 'bg-red-500/15',
    textClass: 'text-red-700 dark:text-red-400',
  },
};

export const PIN_TYPES_BY_LAYER: Record<SystemLayer, SystemPinType[]> = {
  plumbing: [
    'water_shutoff',
    'water_valve',
    'water_heater',
    'sump_pump',
    'hose_bib',
    'cleanout',
    'other',
  ],
  hvac: ['gas_shutoff', 'furnace', 'ac_condenser', 'thermostat', 'air_return', 'other'],
  network: [
    'network_rack',
    'access_point',
    'ethernet_drop',
    'camera',
    'fiber_coax_entry',
    'other',
  ],
  safety: ['fire_extinguisher', 'first_aid', 'radon_fan', 'egress', 'other'],
};

export const PIN_TYPE_META: Record<SystemPinType, { label: string; short: string }> = {
  water_shutoff: { label: 'Main Water Shutoff', short: 'W!' },
  water_valve: { label: 'Water Valve', short: 'WV' },
  water_heater: { label: 'Water Heater', short: 'WH' },
  sump_pump: { label: 'Sump Pump', short: 'SP' },
  hose_bib: { label: 'Hose Bib / Spigot', short: 'HB' },
  cleanout: { label: 'Drain Cleanout', short: 'CO' },
  gas_shutoff: { label: 'Gas Shutoff', short: 'G!' },
  furnace: { label: 'Furnace / Air Handler', short: 'FN' },
  ac_condenser: { label: 'AC Condenser', short: 'AC' },
  thermostat: { label: 'Thermostat', short: 'TH' },
  air_return: { label: 'Air Return / Filter', short: 'AR' },
  network_rack: { label: 'Network Rack / Switch', short: 'NR' },
  access_point: { label: 'Wi-Fi Access Point', short: 'AP' },
  ethernet_drop: { label: 'Ethernet Drop', short: 'RJ' },
  camera: { label: 'PoE Camera', short: 'CM' },
  fiber_coax_entry: { label: 'Fiber / Coax Entry', short: 'IN' },
  fire_extinguisher: { label: 'Fire Extinguisher', short: 'FE' },
  first_aid: { label: 'First Aid Kit', short: 'FA' },
  radon_fan: { label: 'Radon Fan', short: 'RD' },
  egress: { label: 'Emergency Egress', short: 'EX' },
  other: { label: 'Other', short: '•' },
};
