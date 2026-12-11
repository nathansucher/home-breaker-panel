import { MouseEvent as ReactMouseEvent, useRef, useState } from 'react';
import {
  FIXTURE_TYPE_META,
  Fixture,
  FloorDetail,
  Point2D,
  Room,
  formatAmps,
} from '../../types/floor';
import { safeHexColor } from '../../utils/color';
import { polygonBounds, snapToGrid } from '../../utils/floorGeometry';

export type FloorToolMode = 'select' | 'draw_room' | 'draw_polygon' | 'place_pin';

interface FloorCanvasProps {
  floor: FloorDetail;
  toolMode: FloorToolMode;
  readOnly: boolean;
  showGrid: boolean;
  colorByCircuit: boolean;
  unassignedOnly: boolean;
  generatorOnly: boolean;
  zoom: number;
  selectedRoomId: string | null;
  selectedFixtureId: string | null;
  highlightedBreakerId?: string | null;
  highlightedBreakerIds?: Set<string>;
  highlightedRoomIds?: Set<string>;
  onSelectRoom: (room: Room | null) => void;
  onEditRoom: (room: Room) => void;
  onSelectFixture: (fixture: Fixture | null) => void;
  onEditFixture: (fixture: Fixture) => void;
  onCreateRectRoom: (rect: { x: number; y: number; width: number; height: number }) => void;
  onCreatePolygonRoom: (points: Point2D[]) => void;
  onMoveResizeRoom: (
    room: Room,
    next: { x: number; y: number; width: number; height: number; points: Point2D[] | null }
  ) => void;
  onPlacePin: (x: number, y: number) => void;
  onMoveFixture: (fixture: Fixture, x: number, y: number) => void;
}

type DragState =
  | {
      kind: 'move_room';
      room: Room;
      startMouse: Point2D;
      origX: number;
      origY: number;
      origPoints: Point2D[] | null;
      currDx: number;
      currDy: number;
    }
  | {
      kind: 'resize_room';
      room: Room;
      startMouse: Point2D;
      origW: number;
      origH: number;
      currW: number;
      currH: number;
    }
  | {
      kind: 'drag_vertex';
      room: Room;
      vertexIdx: number;
      points: Point2D[];
    }
  | {
      kind: 'move_fixture';
      fixture: Fixture;
      x: number;
      y: number;
    }
  | {
      kind: 'draw_rect';
      start: Point2D;
      curr: Point2D;
    }
  | null;

export function FloorCanvas({
  floor,
  toolMode,
  readOnly,
  showGrid,
  colorByCircuit,
  unassignedOnly,
  generatorOnly,
  zoom,
  selectedRoomId,
  selectedFixtureId,
  highlightedBreakerId,
  highlightedBreakerIds,
  highlightedRoomIds,
  onSelectRoom,
  onEditRoom,
  onSelectFixture,
  onEditFixture,
  onCreateRectRoom,
  onCreatePolygonRoom,
  onMoveResizeRoom,
  onPlacePin,
  onMoveFixture,
}: FloorCanvasProps) {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [drag, setDrag] = useState<DragState>(null);
  const [polyDraft, setPolyDraft] = useState<Point2D[]>([]);
  const [cursorPt, setCursorPt] = useState<Point2D | null>(null);

  function getSvgPoint(e: ReactMouseEvent<SVGSVGElement | SVGElement>, snap = true): Point2D {
    const svg = svgRef.current;
    if (!svg) return { x: 0, y: 0 };
    const rect = svg.getBoundingClientRect();
    const rawX = ((e.clientX - rect.left) / rect.width) * floor.canvas_width;
    const rawY = ((e.clientY - rect.top) / rect.height) * floor.canvas_height;
    const clampedX = Math.max(0, Math.min(floor.canvas_width, rawX));
    const clampedY = Math.max(0, Math.min(floor.canvas_height, rawY));
    return snap
      ? { x: snapToGrid(clampedX), y: snapToGrid(clampedY) }
      : { x: Math.round(clampedX), y: Math.round(clampedY) };
  }

  function handleCanvasMouseDown(e: ReactMouseEvent<SVGSVGElement>) {
    if (e.button !== 0) return;
    const pt = getSvgPoint(e, true);

    if (readOnly || toolMode === 'select') {
      onSelectRoom(null);
      onSelectFixture(null);
      return;
    }

    if (toolMode === 'place_pin') {
      onPlacePin(pt.x, pt.y);
      return;
    }

    if (toolMode === 'draw_room') {
      setDrag({ kind: 'draw_rect', start: pt, curr: pt });
      return;
    }

    if (toolMode === 'draw_polygon') {
      if (polyDraft.length >= 3) {
        const first = polyDraft[0];
        const dist = Math.hypot(pt.x - first.x, pt.y - first.y);
        if (dist <= 18) {
          onCreatePolygonRoom(polyDraft);
          setPolyDraft([]);
          return;
        }
      }
      setPolyDraft((prev) => [...prev, pt]);
    }
  }

  function handleCanvasMouseMove(e: ReactMouseEvent<SVGSVGElement>) {
    const pt = getSvgPoint(e, true);
    setCursorPt(pt);

    if (!drag) return;

    if (drag.kind === 'draw_rect') {
      setDrag({ ...drag, curr: pt });
    } else if (drag.kind === 'move_room') {
      const dx = pt.x - drag.startMouse.x;
      const dy = pt.y - drag.startMouse.y;
      setDrag({ ...drag, currDx: dx, currDy: dy });
    } else if (drag.kind === 'resize_room') {
      const dw = pt.x - drag.startMouse.x;
      const dh = pt.y - drag.startMouse.y;
      setDrag({
        ...drag,
        currW: Math.max(40, snapToGrid(drag.origW + dw)),
        currH: Math.max(40, snapToGrid(drag.origH + dh)),
      });
    } else if (drag.kind === 'drag_vertex') {
      const nextPts = drag.points.map((p, idx) =>
        idx === drag.vertexIdx ? pt : p
      );
      setDrag({ ...drag, points: nextPts });
    } else if (drag.kind === 'move_fixture') {
      const freePt = getSvgPoint(e, false);
      setDrag({ ...drag, x: freePt.x, y: freePt.y });
    }
  }

  function handleCanvasMouseUp() {
    if (!drag) return;

    if (drag.kind === 'draw_rect') {
      const x = Math.min(drag.start.x, drag.curr.x);
      const y = Math.min(drag.start.y, drag.curr.y);
      const width = Math.abs(drag.curr.x - drag.start.x);
      const height = Math.abs(drag.curr.y - drag.start.y);
      if (width >= 40 && height >= 40) {
        onCreateRectRoom({ x, y, width, height });
      }
    } else if (drag.kind === 'move_room') {
      if (drag.currDx !== 0 || drag.currDy !== 0) {
        const nextPoints = drag.origPoints
          ? drag.origPoints.map((p) => ({
              x: p.x + drag.currDx,
              y: p.y + drag.currDy,
            }))
          : null;
        onMoveResizeRoom(drag.room, {
          x: drag.origX + drag.currDx,
          y: drag.origY + drag.currDy,
          width: drag.room.width,
          height: drag.room.height,
          points: nextPoints,
        });
      }
    } else if (drag.kind === 'resize_room') {
      if (drag.currW !== drag.room.width || drag.currH !== drag.room.height) {
        onMoveResizeRoom(drag.room, {
          x: drag.room.x,
          y: drag.room.y,
          width: drag.currW,
          height: drag.currH,
          points: null,
        });
      }
    } else if (drag.kind === 'drag_vertex') {
      const bounds = polygonBounds(drag.points);
      onMoveResizeRoom(drag.room, {
        ...bounds,
        points: drag.points,
      });
    } else if (drag.kind === 'move_fixture') {
      if (drag.x !== drag.fixture.x || drag.y !== drag.fixture.y) {
        onMoveFixture(drag.fixture, drag.x, drag.y);
      }
    }

    setDrag(null);
  }

  function handleCanvasDoubleClick() {
    if (toolMode === 'draw_polygon' && polyDraft.length >= 3) {
      onCreatePolygonRoom(polyDraft);
      setPolyDraft([]);
    }
  }

  const selectedFixture =
    floor.fixtures.find((f) => f.id === selectedFixtureId) ?? null;
  const upstreamGfci =
    selectedFixture?.protected_by_fixture_id
      ? floor.fixtures.find(
          (f) => f.id === selectedFixture.protected_by_fixture_id
        ) ?? null
      : null;

  return (
    <div className="relative overflow-auto rounded-2xl border border-slate-300 bg-slate-900 shadow-inner dark:border-slate-800">
      {toolMode === 'draw_polygon' && polyDraft.length > 0 && (
        <div className="sticky top-2 left-2 z-20 mx-2 mt-2 inline-flex items-center gap-2 rounded-lg border border-amber-500/40 bg-slate-950/90 px-3 py-1.5 text-xs text-amber-300">
          <span>
            Polygon: {polyDraft.length} points. Click start point or double-click to finish.
          </span>
          <button
            type="button"
            onClick={() => setPolyDraft([])}
            className="rounded-sm bg-slate-800 px-1.5 py-0.5 text-[11px] text-slate-300 hover:bg-slate-700"
          >
            Cancel
          </button>
        </div>
      )}

      <div
        className="p-3 inline-block min-w-full"
        style={{
          width: `${Math.round(floor.canvas_width * zoom)}px`,
        }}
      >
        <svg
          ref={svgRef}
          viewBox={`0 0 ${floor.canvas_width} ${floor.canvas_height}`}
          className={`w-full h-auto rounded-xl border border-slate-700 bg-slate-950 select-none ${
            readOnly
              ? 'cursor-default'
              : toolMode === 'place_pin' ||
                  toolMode === 'draw_room' ||
                  toolMode === 'draw_polygon'
                ? 'cursor-crosshair'
                : 'cursor-default'
          }`}
          onMouseDown={handleCanvasMouseDown}
          onMouseMove={handleCanvasMouseMove}
          onMouseUp={handleCanvasMouseUp}
          onDoubleClick={handleCanvasDoubleClick}
        >
          <defs>
            <pattern
              id="hbp-grid"
              width={20}
              height={20}
              patternUnits="userSpaceOnUse"
            >
              <path
                d="M 20 0 L 0 0 0 20"
                fill="none"
                stroke="#1e293b"
                strokeWidth="1"
              />
            </pattern>
            <marker
              id="gfci-arrow"
              viewBox="0 0 10 10"
              refX="8"
              refY="5"
              markerWidth="6"
              markerHeight="6"
              orient="auto-start-reverse"
            >
              <path d="M 0 1 L 10 5 L 0 9 z" fill="#22d3ee" />
            </marker>
          </defs>

          {showGrid && (
            <rect
              x={0}
              y={0}
              width={floor.canvas_width}
              height={floor.canvas_height}
              fill="url(#hbp-grid)"
            />
          )}

          {/* Optional Floor Plan Background Underlay */}
          {floor.background_image && (
            <image
              href={`/api/uploads/${encodeURIComponent(floor.background_image)}`}
              x={0}
              y={0}
              width={floor.canvas_width}
              height={floor.canvas_height}
              preserveAspectRatio="xMidYMid meet"
              opacity={floor.background_opacity}
              style={{ pointerEvents: 'none' }}
            />
          )}

          {/* Rooms */}
          {floor.rooms.map((room) => {
            const isSelected =
              room.id === selectedRoomId ||
              (highlightedRoomIds?.has(room.id) ?? false);
            const movingThis =
              drag?.kind === 'move_room' && drag.room.id === room.id;
            const resizingThis =
              drag?.kind === 'resize_room' && drag.room.id === room.id;
            const draggingVertexThis =
              drag?.kind === 'drag_vertex' && drag.room.id === room.id;

            const dx = movingThis ? drag.currDx : 0;
            const dy = movingThis ? drag.currDy : 0;
            const drawX = room.x + dx;
            const drawY = room.y + dy;
            const drawW = resizingThis ? drag.currW : room.width;
            const drawH = resizingThis ? drag.currH : room.height;

            const activePoints = draggingVertexThis
              ? drag.points
              : room.points
                ? room.points.map((p) => ({ x: p.x + dx, y: p.y + dy }))
                : null;

            const centerX = activePoints
              ? activePoints.reduce((s, p) => s + p.x, 0) / activePoints.length
              : drawX + drawW / 2;
            const centerY = activePoints
              ? activePoints.reduce((s, p) => s + p.y, 0) / activePoints.length
              : drawY + drawH / 2;

            return (
              <g key={room.id}>
                {activePoints ? (
                  <polygon
                    points={activePoints.map((p) => `${p.x},${p.y}`).join(' ')}
                    fill={safeHexColor(room.color, '#334155')}
                    fillOpacity={0.32}
                    stroke={isSelected ? '#fbbf24' : '#94a3b8'}
                    strokeWidth={isSelected ? 3 : 2}
                    className={readOnly ? 'cursor-pointer' : 'cursor-move'}
                    onMouseDown={(e) => {
                      if (toolMode !== 'select') return;
                      e.stopPropagation();
                      onSelectFixture(null);
                      onSelectRoom(room);
                      if (!readOnly) {
                        setDrag({
                          kind: 'move_room',
                          room,
                          startMouse: getSvgPoint(e, true),
                          origX: room.x,
                          origY: room.y,
                          origPoints: room.points,
                          currDx: 0,
                          currDy: 0,
                        });
                      }
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      onEditRoom(room);
                    }}
                  />
                ) : (
                  <rect
                    x={drawX}
                    y={drawY}
                    width={drawW}
                    height={drawH}
                    rx={4}
                    fill={safeHexColor(room.color, '#334155')}
                    fillOpacity={0.32}
                    stroke={isSelected ? '#fbbf24' : '#94a3b8'}
                    strokeWidth={isSelected ? 3 : 2}
                    className={readOnly ? 'cursor-pointer' : 'cursor-move'}
                    onMouseDown={(e) => {
                      if (toolMode !== 'select') return;
                      e.stopPropagation();
                      onSelectFixture(null);
                      onSelectRoom(room);
                      if (!readOnly) {
                        setDrag({
                          kind: 'move_room',
                          room,
                          startMouse: getSvgPoint(e, true),
                          origX: room.x,
                          origY: room.y,
                          origPoints: null,
                          currDx: 0,
                          currDy: 0,
                        });
                      }
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      onEditRoom(room);
                    }}
                  />
                )}

                <text
                  x={centerX}
                  y={centerY}
                  textAnchor="middle"
                  dominantBaseline="middle"
                  fill="#e2e8f0"
                  fontSize="14"
                  fontWeight="600"
                  style={{ pointerEvents: 'none' }}
                >
                  {room.name}
                </text>

                {/* Resize handle for selected rectangle room */}
                {isSelected && !readOnly && !activePoints && toolMode === 'select' && (
                  <rect
                    x={drawX + drawW - 7}
                    y={drawY + drawH - 7}
                    width={14}
                    height={14}
                    rx={2}
                    fill="#fbbf24"
                    stroke="#0f172a"
                    strokeWidth={2}
                    className="cursor-nwse-resize"
                    onMouseDown={(e) => {
                      e.stopPropagation();
                      setDrag({
                        kind: 'resize_room',
                        room,
                        startMouse: getSvgPoint(e, true),
                        origW: room.width,
                        origH: room.height,
                        currW: room.width,
                        currH: room.height,
                      });
                    }}
                  />
                )}

                {/* Vertex handles for selected polygon room */}
                {isSelected &&
                  !readOnly &&
                  activePoints &&
                  toolMode === 'select' &&
                  activePoints.map((pt, idx) => (
                    <circle
                      key={idx}
                      cx={pt.x}
                      cy={pt.y}
                      r={6}
                      fill="#fbbf24"
                      stroke="#0f172a"
                      strokeWidth={2}
                      className="cursor-grab"
                      onMouseDown={(e) => {
                        e.stopPropagation();
                        setDrag({
                          kind: 'drag_vertex',
                          room,
                          vertexIdx: idx,
                          points: activePoints,
                        });
                      }}
                    />
                  ))}
              </g>
            );
          })}

          {/* Draft rectangle room */}
          {drag?.kind === 'draw_rect' && (
            <rect
              x={Math.min(drag.start.x, drag.curr.x)}
              y={Math.min(drag.start.y, drag.curr.y)}
              width={Math.abs(drag.curr.x - drag.start.x)}
              height={Math.abs(drag.curr.y - drag.start.y)}
              fill="#f59e0b"
              fillOpacity={0.2}
              stroke="#fbbf24"
              strokeDasharray="6 4"
              strokeWidth={2}
            />
          )}

          {/* Draft polygon room */}
          {toolMode === 'draw_polygon' && polyDraft.length > 0 && (
            <g style={{ pointerEvents: 'none' }}>
              <polyline
                points={[
                  ...polyDraft,
                  ...(cursorPt ? [cursorPt] : []),
                ]
                  .map((p) => `${p.x},${p.y}`)
                  .join(' ')}
                fill="none"
                stroke="#fbbf24"
                strokeWidth={2.5}
                strokeDasharray="6 4"
              />
              {polyDraft.map((p, i) => (
                <circle
                  key={i}
                  cx={p.x}
                  cy={p.y}
                  r={i === 0 ? 7 : 4}
                  fill={i === 0 ? '#10b981' : '#fbbf24'}
                  stroke="#0f172a"
                  strokeWidth={1.5}
                />
              ))}
            </g>
          )}

          {/* Upstream GFCI Protection dashed chain line */}
          {selectedFixture && upstreamGfci && (
            <line
              x1={selectedFixture.x}
              y1={selectedFixture.y}
              x2={upstreamGfci.x}
              y2={upstreamGfci.y}
              stroke="#22d3ee"
              strokeWidth={2.5}
              strokeDasharray="6 4"
              markerEnd="url(#gfci-arrow)"
              style={{ pointerEvents: 'none' }}
            />
          )}

          {/* Fixture Pins */}
          {floor.fixtures.map((fix) => {
            const draggingFix =
              drag?.kind === 'move_fixture' && drag.fixture.id === fix.id;
            const fx = draggingFix ? drag.x : fix.x;
            const fy = draggingFix ? drag.y : fix.y;

            const meta = FIXTURE_TYPE_META[fix.fixture_type] ?? FIXTURE_TYPE_META.other;
            const pinColor =
              colorByCircuit && fix.breaker_color
                ? safeHexColor(fix.breaker_color, meta.color)
                : meta.color;
            const isSelected = fix.id === selectedFixtureId;
            const isHighlighted =
              (highlightedBreakerId && fix.breaker_id === highlightedBreakerId) ||
              (fix.breaker_id ? (highlightedBreakerIds?.has(fix.breaker_id) ?? false) : false);

            const hiddenByUnassigned = unassignedOnly && fix.breaker_id !== null;
            const hiddenByGen =
              generatorOnly && !fix.breaker_is_generator_backed;
            const dimmed = hiddenByUnassigned || hiddenByGen;

            return (
              <g
                key={fix.id}
                transform={`translate(${fx}, ${fy})`}
                opacity={dimmed ? 0.2 : 1}
                className={readOnly ? 'cursor-pointer' : 'cursor-grab'}
                onMouseDown={(e) => {
                  if (toolMode !== 'select') return;
                  e.stopPropagation();
                  onSelectRoom(null);
                  onSelectFixture(fix);
                  if (!readOnly) {
                    setDrag({
                      kind: 'move_fixture',
                      fixture: fix,
                      x: fix.x,
                      y: fix.y,
                    });
                  }
                }}
                onDoubleClick={(e) => {
                  e.stopPropagation();
                  onEditFixture(fix);
                }}
              >
                <title>
                  {fix.accessories.length > 0
                    ? `${fix.name} — ${formatAmps(fix.total_load_amps)}A (${fix.accessories
                        .map((a) => `${a.name} ×${a.quantity}`)
                        .join(', ')})`
                    : fix.name}
                </title>
                {(isSelected || isHighlighted) && (
                  <circle
                    r={21}
                    fill="none"
                    stroke="#fbbf24"
                    strokeWidth={3}
                  />
                )}
                <circle
                  r={14}
                  fill="#0f172a"
                  stroke={pinColor}
                  strokeWidth={3}
                />
                <text
                  y={1}
                  textAnchor="middle"
                  dominantBaseline="middle"
                  fill="#f8fafc"
                  fontSize="8.5"
                  fontWeight="700"
                >
                  {meta.short}
                </text>

                {/* Breaker slot badge */}
                {fix.breaker_slots_summary && (
                  <g transform="translate(11, -13)">
                    <rect
                      x={-10}
                      y={-7}
                      width={22}
                      height={14}
                      rx={4}
                      fill={safeHexColor(fix.breaker_color, '#1e293b')}
                      stroke="#0f172a"
                      strokeWidth={1}
                    />
                    <text
                      x={1}
                      y={1}
                      textAnchor="middle"
                      dominantBaseline="middle"
                      fill="#ffffff"
                      fontSize="8"
                      fontWeight="700"
                    >
                      #{fix.breaker_slots_summary}
                    </text>
                  </g>
                )}

                {/* Unassigned indicator dot */}
                {!fix.breaker_id && fix.fixture_type !== 'panel_location' && (
                  <circle
                    cx={11}
                    cy={-11}
                    r={4.5}
                    fill="#f59e0b"
                    stroke="#0f172a"
                    strokeWidth={1.5}
                  />
                )}

                {/* Outlet accessory load badge */}
                {fix.total_load_amps > 0 && (() => {
                  const loadLabel = `${formatAmps(fix.total_load_amps)}A`;
                  const pillWidth = Math.max(26, Math.ceil(loadLabel.length * 5.2 + 8));
                  return (
                    <g transform="translate(-2, -13)">
                      <rect
                        x={-pillWidth}
                        y={-7}
                        width={pillWidth}
                        height={14}
                        rx={4}
                        fill="#0f172a"
                        stroke="#f59e0b"
                        strokeWidth={1}
                      />
                      <text
                        x={-pillWidth / 2}
                        y={1}
                        textAnchor="middle"
                        dominantBaseline="middle"
                        fill="#fbbf24"
                        fontSize="7.5"
                        fontWeight="700"
                      >
                        {loadLabel}
                      </text>
                    </g>
                  );
                })()}

                <text
                  y={24}
                  textAnchor="middle"
                  fill="#cbd5e1"
                  fontSize="10"
                  fontWeight="500"
                >
                  {fix.name}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
}
