import { Fixture, Point2D, Room } from '../types/floor';

export const GRID_SIZE = 20;

export function snapToGrid(value: number, grid = GRID_SIZE): number {
  return Math.round(value / grid) * grid;
}

export function polygonBounds(points: Point2D[]): {
  x: number;
  y: number;
  width: number;
  height: number;
} {
  if (points.length === 0) {
    return { x: 0, y: 0, width: 20, height: 20 };
  }

  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;

  for (const pt of points) {
    minX = Math.min(minX, pt.x);
    minY = Math.min(minY, pt.y);
    maxX = Math.max(maxX, pt.x);
    maxY = Math.max(maxY, pt.y);
  }

  return {
    x: minX,
    y: minY,
    width: Math.max(20, maxX - minX),
    height: Math.max(20, maxY - minY),
  };
}

export function dedupePolygonPoints(points: Point2D[]): Point2D[] {
  const out: Point2D[] = [];
  for (const pt of points) {
    const prev = out[out.length - 1];
    if (!prev || prev.x !== pt.x || prev.y !== pt.y) {
      out.push(pt);
    }
  }
  while (
    out.length > 1 &&
    out[out.length - 1].x === out[0].x &&
    out[out.length - 1].y === out[0].y
  ) {
    out.pop();
  }
  return out;
}

export function polygonArea(points: Point2D[]): number {
  if (points.length < 3) return 0;
  let sum = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[(i + 1) % points.length];
    sum += a.x * b.y - b.x * a.y;
  }
  return Math.abs(sum) / 2;
}

export function isValidPolygon(points: Point2D[], minArea = 200): boolean {
  const clean = dedupePolygonPoints(points);
  if (clean.length < 3) return false;
  const distinct = new Set(clean.map((p) => `${p.x},${p.y}`));
  if (distinct.size < 3) return false;
  return polygonArea(clean) >= minArea;
}

export function rectToLShapePoints(room: Room): Point2D[] {
  const { x, y, width: w, height: h } = room;
  if (w < 2 || h < 2) {
    return dedupePolygonPoints([
      { x, y },
      { x: x + w, y },
      { x: x + w, y: y + h },
      { x, y: y + h },
    ]);
  }

  const snappedW = snapToGrid(w * 0.55);
  const snappedH = snapToGrid(h * 0.45);
  const wHalf =
    snappedW > 0 && snappedW < w
      ? snappedW
      : Math.max(1, Math.min(w - 1, Math.round(w * 0.55)));
  const hHalf =
    snappedH > 0 && snappedH < h
      ? snappedH
      : Math.max(1, Math.min(h - 1, Math.round(h * 0.45)));

  return dedupePolygonPoints([
    { x, y },
    { x: x + w, y },
    { x: x + w, y: y + hHalf },
    { x: x + wHalf, y: y + hHalf },
    { x: x + wHalf, y: y + h },
    { x, y: y + h },
  ]);
}

export function getUpstreamGfciChain(
  fixture: Fixture,
  allFixtures: Fixture[]
): Fixture[] {
  const byId = new Map(allFixtures.map((f) => [f.id, f]));
  const chain: Fixture[] = [];
  const seen = new Set<string>([fixture.id]);

  let currId = fixture.protected_by_fixture_id;
  while (currId && !seen.has(currId)) {
    seen.add(currId);
    const parent = byId.get(currId);
    if (!parent) break;
    chain.push(parent);
    currId = parent.protected_by_fixture_id;
  }

  return chain;
}

export function wouldCreateGfciCycle(
  fixtureId: string | undefined | null,
  candidateGfciId: string,
  allFixtures: Fixture[]
): boolean {
  if (!fixtureId) return false;
  if (candidateGfciId === fixtureId) return true;

  const byId = new Map(allFixtures.map((f) => [f.id, f]));
  const seen = new Set<string>();
  let currId: string | null = candidateGfciId;

  while (currId && !seen.has(currId)) {
    if (currId === fixtureId) return true;
    seen.add(currId);
    currId = byId.get(currId)?.protected_by_fixture_id ?? null;
  }

  return false;
}
