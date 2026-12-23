export type AssetCategory =
  | 'hvac'
  | 'plumbing'
  | 'appliance'
  | 'electrical'
  | 'exterior'
  | 'network'
  | 'safety'
  | 'tool'
  | 'other';

export type AssetStatus = 'active' | 'needs_repair' | 'retired';

export type SpecType =
  | 'paint'
  | 'flooring'
  | 'tile'
  | 'lighting'
  | 'filter'
  | 'window'
  | 'hardware'
  | 'other';

export type VendorTrade =
  | 'electrical'
  | 'plumbing'
  | 'hvac'
  | 'roofing'
  | 'general_contractor'
  | 'landscaping'
  | 'appliance'
  | 'handyman'
  | 'inspector'
  | 'other';

export type DocumentType =
  | 'manual'
  | 'receipt'
  | 'warranty'
  | 'permit'
  | 'inspection'
  | 'insurance'
  | 'quote'
  | 'other';

export interface Asset {
  id: string;
  name: string;
  category: AssetCategory;
  status: AssetStatus;
  manufacturer: string;
  model_number: string;
  serial_number: string;
  purchase_date: string | null;
  install_date: string | null;
  purchase_price_cents: number | null;
  warranty_expires_date: string | null;
  expected_lifespan_years: number | null;
  photo_path: string | null;
  floor_id: string | null;
  floor_name: string | null;
  room_id: string | null;
  room_name: string | null;
  fixture_id: string | null;
  fixture_name: string | null;
  panel_id: string | null;
  panel_name: string | null;
  notes: string;
  document_count: number;
  maintenance_count: number;
  created_at: string;
  updated_at: string;
}

export interface UpsertAssetPayload {
  name: string;
  category: AssetCategory;
  status: AssetStatus;
  manufacturer: string;
  model_number: string;
  serial_number: string;
  purchase_date: string | null;
  install_date: string | null;
  purchase_price_cents: number | null;
  warranty_expires_date: string | null;
  expected_lifespan_years: number | null;
  floor_id: string | null;
  room_id: string | null;
  fixture_id: string | null;
  panel_id: string | null;
  notes: string;
}

export interface RoomSpec {
  id: string;
  room_id: string;
  room_name: string;
  floor_id: string;
  floor_name: string;
  spec_type: SpecType;
  label: string;
  brand: string;
  color_name: string;
  color_hex: string | null;
  finish_or_sku: string;
  dimensions_or_qty: string;
  notes: string;
  created_at: string;
  updated_at: string;
}

export interface UpsertRoomSpecPayload {
  room_id: string;
  spec_type: SpecType;
  label: string;
  brand: string;
  color_name: string;
  color_hex: string | null;
  finish_or_sku: string;
  dimensions_or_qty: string;
  notes: string;
}

export interface Vendor {
  id: string;
  name: string;
  trade: VendorTrade;
  phone: string;
  email: string;
  website: string;
  license_number: string;
  notes: string;
  document_count: number;
  created_at: string;
  updated_at: string;
}

export interface UpsertVendorPayload {
  name: string;
  trade: VendorTrade;
  phone: string;
  email: string;
  website: string;
  license_number: string;
  notes: string;
}

export interface HomeDocument {
  id: string;
  title: string;
  doc_type: DocumentType;
  file_path: string;
  original_filename: string;
  mime_type: string;
  file_size_bytes: number;
  asset_id: string | null;
  asset_name: string | null;
  project_id: string | null;
  project_title: string | null;
  room_id: string | null;
  room_name: string | null;
  panel_id: string | null;
  panel_name: string | null;
  vendor_id: string | null;
  vendor_name: string | null;
  notes: string;
  created_at: string;
  updated_at: string;
}

export interface UpdateDocumentPayload {
  title: string;
  doc_type: DocumentType;
  asset_id: string | null;
  project_id: string | null;
  room_id: string | null;
  panel_id: string | null;
  vendor_id: string | null;
  notes: string;
}

export const ASSET_CATEGORY_LABELS: Record<AssetCategory, string> = {
  hvac: 'HVAC',
  plumbing: 'Plumbing',
  appliance: 'Appliance',
  electrical: 'Electrical',
  exterior: 'Exterior',
  network: 'Network',
  safety: 'Safety',
  tool: 'Tool',
  other: 'Other',
};

export const ASSET_STATUS_LABELS: Record<AssetStatus, string> = {
  active: 'Active',
  needs_repair: 'Needs Repair',
  retired: 'Retired',
};

export const SPEC_TYPE_LABELS: Record<SpecType, string> = {
  paint: 'Paint',
  flooring: 'Flooring',
  tile: 'Tile',
  lighting: 'Lighting / Bulbs',
  filter: 'Filter',
  window: 'Window',
  hardware: 'Hardware',
  other: 'Other',
};

export const VENDOR_TRADE_LABELS: Record<VendorTrade, string> = {
  electrical: 'Electrical',
  plumbing: 'Plumbing',
  hvac: 'HVAC',
  roofing: 'Roofing',
  general_contractor: 'General Contractor',
  landscaping: 'Landscaping',
  appliance: 'Appliance Repair',
  handyman: 'Handyman',
  inspector: 'Inspector',
  other: 'Other',
};

export const DOC_TYPE_LABELS: Record<DocumentType, string> = {
  manual: 'Manual',
  receipt: 'Receipt',
  warranty: 'Warranty',
  permit: 'Permit',
  inspection: 'Inspection',
  insurance: 'Insurance',
  quote: 'Quote',
  other: 'Other',
};
