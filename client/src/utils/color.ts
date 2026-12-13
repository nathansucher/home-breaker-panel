const HEX_COLOR_RE = /^#[0-9a-fA-F]{6}$/;

export function safeHexColor(value: string | null | undefined, fallback: string): string {
  if (!value) return fallback;
  const trimmed = value.trim();
  return HEX_COLOR_RE.test(trimmed) ? trimmed : fallback;
}
