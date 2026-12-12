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

function orient2D(p: Point2D, q: Point2D, r: Point2D): number {
  return (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
}

function pointOnSegment(p: Point2D, q: Point2D, r: Point2D): boolean {
  return (
    q.x >= Math.min(p.x, r.x) &&
    q.x <= Math.max(p.x, r.x) &&
    q.y >= Math.min(p.y, r.y) &&
    q.y <= Math.max(p.y, r.y)
  );
}

function segmentsIntersect(
  a: Point2D,
  b: Point2D,
  c: Point2D,
  d: Point2D
): boolean {
  const o1 = orient2D(a, b, c);
  const o2 = orient2D(a, b, d);
  const o3 = orient2D(c, d, a);
  const o4 = orient2D(c, d, b);

  if (((o1 > 0 && o2 < 0) || (o1 < 0 && o2 > 0)) && ((o3 > 0 && o4 < 0) || (o3 < 0 && o4 > 0))) {
    return true;
  }
  if (o1 === 0 && pointOnSegment(a, c, b)) return true;
  if (o2 === 0 && pointOnSegment(a, d, b)) return true;
  if (o3 === 0 && pointOnSegment(c, a, d)) return true;
  if (o4 === 0 && pointOnSegment(c, b, d)) return true;
  return false;
}

export function hasPolygonSelfIntersection(points: Point2D[]): boolean {
  const clean = dedupePolygonPoints(points);
  const n = clean.length;
  if (n < 3) return false;

  for (let i = 0; i < n; i++) {
    const a = clean[i];
    const b = clean[(i + 1) % n];

    for (let j = i + 1; j < n; j++) {
      const c = clean[j];
      const d = clean[(j + 1) % n];

      if (j === i + 1) {
        // Adjacent edges sharing vertex b (= c): reject 180-degree fold-back
        if (orient2D(a, b, d) === 0 && (pointOnSegment(a, d, b) || pointOnSegment(b, a, d))) {
          return true;
        }
        continue;
      }

      if (i === 0 && j === n - 1) {
        // Closing edge sharing vertex a (= d): reject 180-degree fold-back
        if (orient2D(c, a, b) === 0 && (pointOnSegment(c, b, a) || pointOnSegment(a, c, b))) {
          return true;
        }
        continue;
      }

      if (segmentsIntersect(a, b, c, d)) {
        return true;
      }
    }
  }

  return false;
}

export function isValidPolygon(points: Point2D[], minArea = 200): boolean {
  const clean = dedupePolygonPoints(points);
  if (clean.length < 3) return false;
  const distinct = new Set(clean.map((p) => `${p.x},${p.y}`));
  if (distinct.size < 3) return false;
  if (polygonArea(clean) < minArea) return false;
  return !hasPolygonSelfIntersection(clean);
}

export function truncateLabel(text: string, maxLen = 20): string {
  if (text.length <= maxLen) return text;
  return `${text.slice(0, maxLen - 1).trimEnd()}…`;
}

export interface LabelBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export function computeClampedRoomLabelPos(
  name: string,
  centerX: number,
  centerY: number,
  canvasWidth: number,
  canvasHeight: number
): LabelBox {
  const estWidth = Math.max(24, name.length * 8.4);
  const halfW = estWidth / 2;
  const padX = 10;
  const padY = 12;

  const x =
    estWidth + padX * 2 >= canvasWidth
      ? canvasWidth / 2
      : Math.max(halfW + padX, Math.min(canvasWidth - halfW - padX, centerX));

  const y =
    canvasHeight <= padY * 2
      ? canvasHeight / 2
      : Math.max(padY, Math.min(canvasHeight - padY, centerY));

  return { x, y, width: estWidth, height: 18 };
}

export interface FixtureLabelPlacement {
  label: string;
  dx: number;
  dy: number;
  pillWidth: number;
}

interface BoundsRect {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

function overlapArea(a: BoundsRect, b: BoundsRect): number {
  const ox = Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left));
  const oy = Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top));
  return ox * oy;
}

export function computeFixtureLabelPlacements(
  fixtures: Fixture[],
  roomLabelBoxes: LabelBox[],
  canvasWidth: number,
  canvasHeight: number,
  dragFixtureId?: string | null,
  dragX?: number,
  dragY?: number
): Map<string, FixtureLabelPlacement> {
  const result = new Map<string, FixtureLabelPlacement>();
  const pillHeight = 14;
  const edgeMargin = 4;

  const coordsById = new Map<string, Point2D>();
  for (const fix of fixtures) {
    if (fix.id === dragFixtureId && dragX !== undefined && dragY !== undefined) {
      coordsById.set(fix.id, { x: dragX, y: dragY });
    } else {
      coordsById.set(fix.id, { x: fix.x, y: fix.y });
    }
  }

  const staticObstacles: BoundsRect[] = roomLabelBoxes.map((r) => ({
    left: r.x - r.width / 2 - 4,
    right: r.x + r.width / 2 + 4,
    top: r.y - r.height / 2 - 3,
    bottom: r.y + r.height / 2 + 3,
  }));

  const placedLabelRects: BoundsRect[] = [];

  for (const fix of fixtures) {
    const pos = coordsById.get(fix.id) ?? { x: fix.x, y: fix.y };
    const label = truncateLabel(fix.name, 20);
    const pillWidth = Math.max(28, label.length * 5.8 + 10);
    const halfW = pillWidth / 2;

    const clampedX =
      pillWidth + edgeMargin * 2 >= canvasWidth
        ? canvasWidth / 2
        : Math.max(halfW + edgeMargin, Math.min(canvasWidth - halfW - edgeMargin, pos.x));
    const dx = clampedX - pos.x;

    const hasTopBadge = Boolean(
      fix.breaker_slots_summary || fix.total_load_amps > 0
    );
    const candidates = [
      25,
      hasTopBadge ? -29 : -23,
      40,
      hasTopBadge ? -44 : -38,
    ];

    let bestDy = candidates[0];
    let bestScore = Infinity;

    for (const candidateDy of candidates) {
      const cy = pos.y + candidateDy;
      const top = cy - pillHeight / 2;
      const bottom = cy + pillHeight / 2;
      if (top < 2 || bottom > canvasHeight - 2) continue;

      const box: BoundsRect = {
        left: clampedX - halfW,
        right: clampedX + halfW,
        top,
        bottom,
      };

      let penalty = 0;
      for (const obs of staticObstacles) {
        penalty += overlapArea(box, obs);
      }
      for (const placed of placedLabelRects) {
        penalty += overlapArea(box, placed);
      }
      for (const [otherId, otherPos] of coordsById.entries()) {
        if (otherId === fix.id) continue;
        penalty += overlapArea(box, {
          left: otherPos.x - 15,
          right: otherPos.x + 15,
          top: otherPos.y - 15,
          bottom: otherPos.y + 15,
        });
      }

      if (penalty === 0) {
        bestDy = candidateDy;
        bestScore = 0;
        break;
      }

      if (penalty < bestScore) {
        bestScore = penalty;
        bestDy = candidateDy;
      }
    }

    if (bestScore === Infinity) {
      // Fallback if canvas is too short for any candidate
      const minY = pillHeight / 2 + 2;
      const maxY = Math.max(minY, canvasHeight - pillHeight / 2 - 2);
      const clampedY = Math.max(minY, Math.min(maxY, pos.y + 25));
      bestDy = clampedY - pos.y;
    }

    const finalCy = pos.y + bestDy;
    placedLabelRects.push({
      left: clampedX - halfW - 2,
      right: clampedX + halfW + 2,
      top: finalCy - pillHeight / 2 - 2,
      bottom: finalCy + pillHeight / 2 + 2,
    });

    result.set(fix.id, { label, dx, dy: bestDy, pillWidth });
  }

  return result;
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
