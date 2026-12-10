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

export function rectToLShapePoints(room: Room): Point2D[] {
  const { x, y, width: w, height: h } = room;
  const wHalf = snapToGrid(w * 0.55);
  const hHalf = snapToGrid(h * 0.45);
  return [
    { x, y },
    { x: x + w, y },
    { x: x + w, y: y + hHalf },
    { x: x + wHalf, y: y + hHalf },
    { x: x + wHalf, y: y + h },
    { x, y: y + h },
  ];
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
