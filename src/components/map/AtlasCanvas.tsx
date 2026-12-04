import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Crosshair, Layers, LocateFixed, Minus, Plus, Compass } from 'lucide-react';
import { atlasApi } from '@/lib/ipc';
import {
  getChipoSpawns,
  isPointCompleted,
  resolveActiveArea,
  useAtlasStore,
} from '@/stores/atlasStore';
import {
  assetUrl,
  ENCOUNTER_META,
  pointEncounterKind,
  pointInArea,
  type MapPoint,
  type WikiFeature,
} from '@/types/atlas';

const DEFAULT_EXPLORE_ZOOM = 1.52;

const PIN_FILES: Partial<Record<WikiFeature, string>> = {
  ChipoPuzzle: 'icons/kibo-puzzle.png',
  ExplorationChallenge: 'icons/challenge.png',
  Umi: 'icons/wumi.png',
  Astraxiom: 'icons/astraxiom.png',
  StarNode: 'icons/teleport-star-blue.png',
  SimpleNode: 'icons/teleport-simple-blue.png',
  TeleportPortal: 'icons/teleport-portal.png',
};

function unitsPerTile(zoom: number): number {
  return 256 * Math.pow(2, 7 - zoom);
}

function clipGuideLine(
  sx: number,
  sy: number,
  tx: number,
  ty: number,
  w: number,
  h: number,
): [number, number] {
  const pad = 16;
  if (tx >= pad && tx <= w - pad && ty >= pad && ty <= h - pad) return [tx, ty];
  const dx = tx - sx;
  const dy = ty - sy;
  let ratio = 1;
  if (tx < pad && dx < 0) ratio = Math.min(ratio, (pad - sx) / dx);
  if (tx > w - pad && dx > 0) ratio = Math.min(ratio, (w - pad - sx) / dx);
  if (ty < pad && dy < 0) ratio = Math.min(ratio, (pad - sy) / dy);
  if (ty > h - pad && dy > 0) ratio = Math.min(ratio, (h - pad - sy) / dy);
  ratio = Math.max(0, ratio);
  return [sx + dx * ratio, sy + dy * ratio];
}

export const AtlasCanvas: React.FC<{
  guidedTarget: MapPoint | null;
  inspectorOpen?: boolean;
}> = ({ guidedTarget, inspectorOpen = false }) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);

  const dataset = useAtlasStore((s) => s.dataset);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const navSection = useAtlasStore((s) => s.navSection);
  const enabledKinds = useAtlasStore((s) => s.enabledKinds);
  const onlyAerial = useAtlasStore((s) => s.onlyAerial);
  const showWikiBasePoints = useAtlasStore((s) => s.showWikiBasePoints);
  const aerialPickMode = useAtlasStore((s) => s.aerialPickMode);
  const selectedPointId = useAtlasStore((s) => s.selectedPointId);
  const selectPoint = useAtlasStore((s) => s.selectPoint);
  const togglePointAerial = useAtlasStore((s) => s.togglePointAerial);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const chipoCatalog = useAtlasStore((s) => s.chipoCatalog);
  const selectedChipoId = useAtlasStore((s) => s.selectedChipoId);
  const selectedSpawnPointId = useAtlasStore((s) => s.selectedSpawnPointId);
  const selectSpawnPoint = useAtlasStore((s) => s.selectSpawnPoint);
  const chipoCompletedRoutes = useAtlasStore((s) => s.chipoCompletedRoutes);
  const chipoAllRegions = useAtlasStore((s) => s.chipoAllRegions);
  const locatePlayerNow = useAtlasStore((s) => s.locatePlayerNow);
  const calibrationOpen = useAtlasStore((s) => s.calibrationOpen);
  const calibrationLandmarks = useAtlasStore((s) => s.calibrationLandmarks);
  const pendingMiniLandmark = useAtlasStore((s) => s.pendingMiniLandmark);
  const addCalibrationMapPoint = useAtlasStore((s) => s.addCalibrationMapPoint);
  const mapFocusRequest = useAtlasStore((s) => s.mapFocusRequest);
  const followPlayerSeq = useAtlasStore((s) => s.followPlayerSeq);
  const setShowWikiBasePoints = useAtlasStore((s) => s.setShowWikiBasePoints);
  const theme = useAtlasStore((s) => s.theme);
  const initialized = useAtlasStore((s) => s.initialized);

  const [followPlayer, setFollowPlayer] = useState(true);
  const [layerMenuOpen, setLayerMenuOpen] = useState(false);

  // Mutable camera state for 120fps smooth rAF rendering without React re-renders per frame
  const cameraRef = useRef({
    cx: 4096,
    cy: 4096,
    zoom: DEFAULT_EXPLORE_ZOOM,
    dragging: false,
    didDrag: false,
    dragStartX: 0,
    dragStartY: 0,
    startCx: 4096,
    startCy: 4096,
    initializedMapId: '',
  });

  // Image caches (with full retry & concurrency control so HD tiles never stall as mosaic)
  type RemoteTileEntry = {
    status: 'loading' | 'ready' | 'failed';
    img?: HTMLImageElement;
    attempts: number;
    retryAfter: number;
    permanent: boolean;
  };
  const overviewImgRef = useRef<HTMLImageElement | null>(null);
  const overviewTilesRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const remoteTilesRef = useRef<Map<string, RemoteTileEntry>>(new Map());
  const inFlightTilesRef = useRef(0);
  const prevVisibleTileKeysRef = useRef<Set<string>>(new Set());
  const activeMapIdRef = useRef('');
  const pinIconsRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const portraitSheetRef = useRef<HTMLImageElement | null>(null);
  const [assetTick, setAssetTick] = useState(0);

  // Load pin icons & portrait sheet once assetBaseUrl is resolved by bootstrap()
  useEffect(() => {
    if (!initialized) return;
    pinIconsRef.current.clear();
    portraitSheetRef.current = null;
    for (const [feat, rel] of Object.entries(PIN_FILES)) {
      if (!rel) continue;
      const img = new Image();
      img.src = assetUrl(rel);
      img.onload = () => {
        pinIconsRef.current.set(feat, img);
        setAssetTick((t) => t + 1);
      };
    }
    const sheet = new Image();
    sheet.src = assetUrl('chipo/portraits.png');
    sheet.onload = () => {
      portraitSheetRef.current = sheet;
      setAssetTick((t) => t + 1);
    };
  }, [initialized]);

  // Load base map overview or minZoom tiles when map changes
  useEffect(() => {
    overviewImgRef.current = null;
    overviewTilesRef.current.clear();
    remoteTilesRef.current.clear();
    prevVisibleTileKeysRef.current.clear();
    inFlightTilesRef.current = 0;
    if (!dataset) return;
    activeMapIdRef.current = dataset.map.id;

    const map = dataset.map;
    if (cameraRef.current.initializedMapId !== map.id) {
      const isFirstMapInit = cameraRef.current.initializedMapId === '';
      if (telemetry.mapId === map.id && telemetry.x != null && telemetry.y != null) {
        cameraRef.current.cx = telemetry.x;
        cameraRef.current.cy = telemetry.y;
      } else {
        cameraRef.current.cx = map.width / 2;
        cameraRef.current.cy = map.height / 2;
      }
      if (isFirstMapInit) {
        cameraRef.current.zoom = DEFAULT_EXPLORE_ZOOM;
      }
      cameraRef.current.initializedMapId = map.id;
    }

    if (map.overviewImage) {
      const img = new Image();
      img.src = assetUrl(map.overviewImage);
      img.onload = () => {
        overviewImgRef.current = img;
        setAssetTick((t) => t + 1);
      };
    } else if (map.tileGrid) {
      const { zoom, left, right, top, bottom } = map.tileGrid;
      for (let ty = top; ty <= bottom; ty++) {
        for (let tx = left; tx <= right; tx++) {
          const key = `${zoom}/${tx}/${ty}`;
          const img = new Image();
          img.src = assetUrl(`maps/tiles/${map.id}/${zoom}/${tx}_${ty}.png`);
          img.onload = () => {
            overviewTilesRef.current.set(key, img);
            setAssetTick((t) => t + 1);
          };
        }
      }
    }
  }, [dataset]);

  // Focus requests (pan only — NEVER forcibly change the user's current zoom level)
  useEffect(() => {
    if (!mapFocusRequest || !dataset) return;
    setFollowPlayer(false);
    cameraRef.current.cx = mapFocusRequest.x;
    cameraRef.current.cy = mapFocusRequest.y;
    setAssetTick((t) => t + 1);
  }, [mapFocusRequest, dataset]);

  // Auto-follow player trigger when clicking Explore (pan only — preserve current zoom)
  useEffect(() => {
    if (followPlayerSeq === 0) return;
    setFollowPlayer(true);
    if (telemetry.x != null && telemetry.y != null) {
      cameraRef.current.cx = telemetry.x;
      cameraRef.current.cy = telemetry.y;
      setAssetTick((t) => t + 1);
    }
  }, [followPlayerSeq]);

  // Smooth follow player
  useEffect(() => {
    if (
      followPlayer &&
      !calibrationOpen &&
      telemetry.isFresh &&
      telemetry.mapId === dataset?.map.id &&
      telemetry.x != null &&
      telemetry.y != null
    ) {
      cameraRef.current.cx = telemetry.x;
      cameraRef.current.cy = telemetry.y;
    }
  }, [followPlayer, calibrationOpen, telemetry, dataset?.map.id]);

  const activeArea = useMemo(
    () => resolveActiveArea(dataset, selectedAreaMode, telemetry),
    [dataset, selectedAreaMode, telemetry],
  );

  const selectedChipo = useMemo(
    () => chipoCatalog?.items.find((i) => i.id === selectedChipoId) ?? null,
    [chipoCatalog, selectedChipoId],
  );

  const isChipoMode = navSection === 'chipo' || navSection === 'favorites';

  const chipoSpawns = useMemo(() => {
    if (!isChipoMode || !dataset || !selectedChipo) {
      return { all: [] as MapPoint[], remaining: [] as MapPoint[], habitatOnly: false };
    }
    const key = `${dataset.map.id}:${selectedChipo.id}`;
    const chipoArea = navSection === 'favorites' || chipoAllRegions ? null : activeArea;
    const scoped = getChipoSpawns(dataset, selectedChipo, chipoArea, chipoCompletedRoutes[key] ?? []);
    if (scoped.all.length === 0 && chipoArea) {
      return getChipoSpawns(dataset, selectedChipo, null, chipoCompletedRoutes[key] ?? []);
    }
    return scoped;
  }, [isChipoMode, navSection, chipoAllRegions, dataset, selectedChipo, activeArea, chipoCompletedRoutes]);

  // Pre-filter visible points so paint loop stays ultra-fast
  const visiblePoints = useMemo(() => {
    if (!dataset) return [] as MapPoint[];
    const out: MapPoint[] = [];
    for (const p of dataset.points) {
      const done = isPointCompleted(p, pointProgress);
      if (done) continue;
      if (p.icon === 'StarNode' || p.icon === 'SimpleNode' || p.icon === 'TeleportPortal') {
        out.push(p);
        continue;
      }
      if (isChipoMode) {
        if (showWikiBasePoints && p.icon === 'None') out.push(p);
        continue;
      }
      const kind = pointEncounterKind(p);
      if (kind) {
        if (!enabledKinds[kind]) continue;
        if (activeArea) {
          if (p.icon === 'FixedChest' || p.icon === 'Reading') {
            if (!pointInArea(activeArea, p.x, p.y)) continue;
          } else if (p.areaId !== activeArea.id) {
            continue;
          }
        }
        if (onlyAerial && !pointProgress[p.id]?.isAerial) continue;
        out.push(p);
      } else if (showWikiBasePoints) {
        out.push(p);
      }
    }
    return out;
  }, [dataset, pointProgress, isChipoMode, enabledKinds, activeArea, onlyAerial, showWikiBasePoints]);

  const clampCamera = (w: number, h: number) => {
    if (!dataset) return;
    const cam = cameraRef.current;
    const mw = dataset.map.width;
    const mh = dataset.map.height;
    const halfX = Math.min(mw / 2, w / (2 * cam.zoom));
    const halfY = Math.min(mh / 2, h / (2 * cam.zoom));
    cam.cx = Math.max(halfX * 0.4, Math.min(mw - halfX * 0.4, cam.cx));
    cam.cy = Math.max(halfY * 0.4, Math.min(mh - halfY * 0.4, cam.cy));
  };

  // Main render loop (animated dashed guide line + smooth pulse)
  useEffect(() => {
    let rafId = 0;

    const render = (ts: number) => {
      const canvas = canvasRef.current;
      const container = containerRef.current;
      if (!canvas || !container) {
        rafId = requestAnimationFrame(render);
        return;
      }
      const dpr = window.devicePixelRatio || 1;
      const w = container.clientWidth;
      const h = container.clientHeight;
      if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
        canvas.width = Math.floor(w * dpr);
        canvas.height = Math.floor(h * dpr);
      }
      const ctx = canvas.getContext('2d');
      if (!ctx) return;

      ctx.save();
      ctx.scale(dpr, dpr);

      // Background
      ctx.fillStyle = theme === 'dark' ? '#0B101B' : '#DFE9F3';
      ctx.fillRect(0, 0, w, h);

      if (!dataset) {
        ctx.fillStyle = '#94A3B8';
        ctx.font = '600 14px Inter, Microsoft YaHei UI';
        ctx.textAlign = 'center';
        ctx.fillText('正在载入星原世界底图…', w / 2, h / 2);
        ctx.restore();
        rafId = requestAnimationFrame(render);
        return;
      }

      const map = dataset.map;
      const cam = cameraRef.current;
      clampCamera(w, h);

      const toScreenX = (wx: number) => w / 2 + (wx - cam.cx) * cam.zoom;
      const toScreenY = (wy: number) => h / 2 + (wy - cam.cy) * cam.zoom;
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = 'high';

      // 1. Base map layer
      if (map.overviewImage && overviewImgRef.current) {
        const dx = toScreenX(0);
        const dy = toScreenY(0);
        ctx.drawImage(overviewImgRef.current, dx, dy, map.width * cam.zoom, map.height * cam.zoom);
      } else if (map.tileGrid) {
        const { zoom: baseZ, left, right, top, bottom } = map.tileGrid;
        const baseStride = unitsPerTile(baseZ);
        for (let ty = top; ty <= bottom; ty++) {
          for (let tx = left; tx <= right; tx++) {
            const img = overviewTilesRef.current.get(`${baseZ}/${tx}/${ty}`);
            if (!img) continue;
            const wx = map.width / 2 + tx * baseStride;
            const wy = map.height / 2 + ty * baseStride;
            ctx.drawImage(
              img,
              toScreenX(wx),
              toScreenY(wy),
              baseStride * cam.zoom + 0.8,
              baseStride * cam.zoom + 0.8,
            );
          }
        }

        // High-res on-demand tile pyramid overlay (zoom fallback + concurrency queue + auto-retry)
        const desiredZ = Math.max(
          map.minZoom,
          Math.min(map.maxZoom, Math.round(7 + Math.log2(cam.zoom))),
        );
        if (desiredZ > map.minZoom && map.tileUrl) {
          const vl = Math.max(0, cam.cx - w / (2 * cam.zoom));
          const vr = Math.min(map.width - 1, cam.cx + w / (2 * cam.zoom));
          const vt = Math.max(0, cam.cy - h / (2 * cam.zoom));
          const vb = Math.min(map.height - 1, cam.cy + h / (2 * cam.zoom));

          // First paint any already-loaded lower-zoom cached tiles as sharp intermediate fallback
          for (let fallbackZ = map.minZoom + 1; fallbackZ < desiredZ; fallbackZ++) {
            const fStride = unitsPerTile(fallbackZ);
            const fMin = -Math.ceil(map.width / (2 * fStride));
            const fMax = Math.ceil(map.width / (2 * fStride)) - 1;
            const ftL = Math.max(fMin, Math.floor((vl - map.width / 2) / fStride));
            const ftR = Math.min(fMax, Math.floor((vr - map.width / 2) / fStride));
            const ftT = Math.max(fMin, Math.floor((vt - map.height / 2) / fStride));
            const ftB = Math.min(fMax, Math.floor((vb - map.height / 2) / fStride));
            for (let ty = ftT; ty <= ftB; ty++) {
              for (let tx = ftL; tx <= ftR; tx++) {
                const fEntry = remoteTilesRef.current.get(`${map.id}/${fallbackZ}/${tx}/${ty}`);
                if (fEntry?.status === 'ready' && fEntry.img) {
                  const wx = map.width / 2 + tx * fStride;
                  const wy = map.height / 2 + ty * fStride;
                  ctx.drawImage(
                    fEntry.img,
                    toScreenX(wx),
                    toScreenY(wy),
                    fStride * cam.zoom + 0.8,
                    fStride * cam.zoom + 0.8,
                  );
                }
              }
            }
          }

          // Now paint & fetch target high-res desiredZ tiles
          const stride = unitsPerTile(desiredZ);
          const minIdx = -Math.ceil(map.width / (2 * stride));
          const maxIdx = Math.ceil(map.width / (2 * stride)) - 1;
          const tLeft = Math.max(minIdx, Math.floor((vl - map.width / 2) / stride));
          const tRight = Math.min(maxIdx, Math.floor((vr - map.width / 2) / stride));
          const tTop = Math.max(minIdx, Math.floor((vt - map.height / 2) / stride));
          const tBottom = Math.min(maxIdx, Math.floor((vb - map.height / 2) / stride));
          const nowMs = Date.now();
          const currentVisibleKeys = new Set<string>();

          const triggerTileFetch = (entry: RemoteTileEntry, tx: number, ty: number) => {
            if (inFlightTilesRef.current >= 6) return;
            const reqMapId = map.id;
            entry.status = 'loading';
            entry.attempts += 1;
            inFlightTilesRef.current += 1;
            void atlasApi
              .fetchRemoteTile(reqMapId, desiredZ, tx, ty)
              .then((url) => {
                if (activeMapIdRef.current !== reqMapId) {
                  inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                  return;
                }
                const img = new Image();
                img.onload = () => {
                  inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                  if (activeMapIdRef.current !== reqMapId) return;
                  entry.status = 'ready';
                  entry.img = img;
                  setAssetTick((t) => t + 1);
                };
                img.onerror = () => {
                  inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                  if (activeMapIdRef.current !== reqMapId) return;
                  entry.status = 'failed';
                  entry.retryAfter = Date.now() + 1800 * Math.pow(2, Math.min(2, entry.attempts - 1));
                };
                img.src = url;
              })
              .catch((err) => {
                inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                if (activeMapIdRef.current !== reqMapId) return;
                const msg = String(err ?? '');
                entry.status = 'failed';
                if (msg.includes('PERMANENT:') || msg.includes('offline-preview')) {
                  entry.permanent = true;
                } else {
                  entry.retryAfter = Date.now() + 1800 * Math.pow(2, Math.min(2, entry.attempts - 1));
                }
              });
          };

          for (let ty = tTop; ty <= tBottom; ty++) {
            for (let tx = tLeft; tx <= tRight; tx++) {
              const key = `${map.id}/${desiredZ}/${tx}/${ty}`;
              currentVisibleKeys.add(key);
              let entry = remoteTilesRef.current.get(key);
              if (!entry) {
                entry = { status: 'failed', attempts: 0, retryAfter: 0, permanent: false };
                remoteTilesRef.current.set(key, entry);
                triggerTileFetch(entry, tx, ty);
              } else if (entry.status === 'ready' && entry.img) {
                const wx = map.width / 2 + tx * stride;
                const wy = map.height / 2 + ty * stride;
                ctx.drawImage(
                  entry.img,
                  toScreenX(wx),
                  toScreenY(wy),
                  stride * cam.zoom + 0.8,
                  stride * cam.zoom + 0.8,
                );
              } else if (entry.status === 'failed' && !entry.permanent) {
                // Re-entering viewport resets transient failure budget
                if (!prevVisibleTileKeysRef.current.has(key)) {
                  entry.attempts = 0;
                  entry.retryAfter = 0;
                }
                if (entry.attempts < 3 && nowMs >= entry.retryAfter) {
                  triggerTileFetch(entry, tx, ty);
                }
              }
            }
          }
          prevVisibleTileKeysRef.current = currentVisibleKeys;
        }
      }

      // 2. Active subregion glowing polygon outline
      if (activeArea && activeArea.outline.length >= 3) {
        ctx.save();
        ctx.beginPath();
        activeArea.outline.forEach(([ox, oy], i) => {
          const sx = toScreenX(ox);
          const sy = toScreenY(oy);
          if (i === 0) ctx.moveTo(sx, sy);
          else ctx.lineTo(sx, sy);
        });
        ctx.closePath();
        ctx.fillStyle = 'rgba(45, 212, 191, 0.09)';
        ctx.fill();
        ctx.strokeStyle = 'rgba(56, 189, 248, 0.85)';
        ctx.lineWidth = 2.2;
        ctx.shadowColor = 'rgba(56, 189, 248, 0.55)';
        ctx.shadowBlur = 12;
        ctx.stroke();
        ctx.restore();
      }

      // 3. Markers inside viewport
      const pinSize = cam.zoom < 0.16 ? 24 : cam.zoom < 0.35 ? 30 : 34;
      const viewPad = 60;

      for (const p of visiblePoints) {
        const sx = toScreenX(p.x);
        const sy = toScreenY(p.y);
        if (sx < -viewPad || sx > w + viewPad || sy < -viewPad || sy > h + viewPad) continue;

        if (p.icon === 'None') {
          ctx.beginPath();
          ctx.arc(sx, sy, p.id === selectedPointId ? 6 : 2.5, 0, Math.PI * 2);
          ctx.fillStyle = p.id === selectedPointId ? '#F5B942' : 'rgba(226, 232, 240, 0.65)';
          ctx.fill();
          continue;
        }

        const isSelected = p.id === selectedPointId;
        const isTeleport =
          p.icon === 'StarNode' || p.icon === 'SimpleNode' || p.icon === 'TeleportPortal';
        const iconImg = pinIconsRef.current.get(p.icon);
        const r = (isSelected ? pinSize + 4 : pinSize) / 2;

        if (!isTeleport) {
          // Sleek dark-teal astral medallion behind encounter/collectible icons
          ctx.save();
          ctx.beginPath();
          ctx.arc(sx, sy, r, 0, Math.PI * 2);
          const kind = pointEncounterKind(p);
          const metaColor = kind ? ENCOUNTER_META[kind].color : '#38bdf8';
          ctx.fillStyle =
            p.icon === 'FixedChest'
              ? 'rgba(120, 63, 18, 0.92)'
              : p.icon === 'Reading'
                ? 'rgba(67, 56, 148, 0.92)'
                : 'rgba(13, 42, 58, 0.92)';
          ctx.shadowColor = isSelected ? 'rgba(245, 185, 66, 0.7)' : 'rgba(2, 6, 23, 0.55)';
          ctx.shadowBlur = isSelected ? 14 : 6;
          ctx.fill();
          ctx.lineWidth = isSelected ? 2.5 : 1.5;
          ctx.strokeStyle = isSelected ? '#F5B942' : metaColor;
          ctx.stroke();
          ctx.restore();
        }

        if (iconImg) {
          const drawS = isTeleport ? r * 2.1 : r * 1.38;
          ctx.drawImage(iconImg, sx - drawS / 2, sy - drawS / 2, drawS, drawS);
        } else if (p.icon === 'FixedChest' || p.icon === 'Reading') {
          // Crisp vector chest / book glyph
          ctx.save();
          ctx.strokeStyle = '#FFFFFF';
          ctx.lineWidth = 1.6;
          ctx.lineJoin = 'round';
          const u = r * 0.48;
          if (p.icon === 'Reading') {
            ctx.beginPath();
            ctx.moveTo(sx - u * 1.1, sy - u * 0.8);
            ctx.lineTo(sx, sy - u * 0.45);
            ctx.lineTo(sx + u * 1.1, sy - u * 0.8);
            ctx.lineTo(sx + u * 1.1, sy + u * 0.65);
            ctx.lineTo(sx, sy + u);
            ctx.lineTo(sx - u * 1.1, sy + u * 0.65);
            ctx.closePath();
            ctx.stroke();
            ctx.beginPath();
            ctx.moveTo(sx, sy - u * 0.45);
            ctx.lineTo(sx, sy + u);
            ctx.stroke();
          } else {
            ctx.strokeRect(sx - u * 1.1, sy - u * 0.75, u * 2.2, u * 1.5);
            ctx.beginPath();
            ctx.moveTo(sx - u * 1.1, sy - u * 0.15);
            ctx.lineTo(sx + u * 1.1, sy - u * 0.15);
            ctx.moveTo(sx, sy - u * 0.15);
            ctx.lineTo(sx, sy + u * 0.35);
            ctx.stroke();
          }
          ctx.restore();
        }

        // Aerial badge
        if (pointProgress[p.id]?.isAerial) {
          ctx.save();
          ctx.fillStyle = '#F5B942';
          ctx.beginPath();
          ctx.roundRect(sx + r * 0.4, sy - r * 1.15, 16, 15, 4);
          ctx.fill();
          ctx.fillStyle = '#0B101B';
          ctx.font = '700 10px Inter, Microsoft YaHei UI';
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.fillText('空', sx + r * 0.4 + 8, sy - r * 1.15 + 8);
          ctx.restore();
        }
      }

      // 4. Chipo Spawn Markers (with crisp portrait sprites!)
      if (isChipoMode && selectedChipo && chipoSpawns.remaining.length > 0) {
        const sheet = portraitSheetRef.current;
        const portrait = selectedChipo.portrait;
        const spawnR = cam.zoom < 0.18 ? 16 : 21;

        chipoSpawns.remaining.forEach((sp, idx) => {
          const sx = toScreenX(sp.x);
          const sy = toScreenY(sp.y);
          if (sx < -40 || sx > w + 40 || sy < -40 || sy > h + 40) return;

          const isTarget = guidedTarget?.id === sp.id || selectedSpawnPointId === sp.id;
          const isConditional =
            chipoSpawns.habitatOnly || sp.conditionalChipos.includes(selectedChipo.id);

          ctx.save();
          ctx.beginPath();
          ctx.arc(sx, sy, spawnR, 0, Math.PI * 2);
          ctx.fillStyle = isConditional ? 'rgba(13, 25, 42, 0.72)' : 'rgba(14, 116, 144, 0.92)';
          ctx.shadowColor = isTarget ? 'rgba(245, 185, 66, 0.85)' : 'rgba(2, 6, 23, 0.65)';
          ctx.shadowBlur = isTarget ? 18 : 8;
          ctx.fill();

          if (sheet && portrait) {
            ctx.save();
            ctx.beginPath();
            ctx.arc(sx, sy, spawnR - 2.5, 0, Math.PI * 2);
            ctx.clip();
            ctx.drawImage(
              sheet,
              portrait.x,
              portrait.y,
              portrait.w,
              portrait.h,
              sx - spawnR + 2,
              sy - spawnR + 2,
              (spawnR - 2) * 2,
              (spawnR - 2) * 2,
            );
            ctx.restore();
          } else {
            ctx.fillStyle = '#FFFFFF';
            ctx.font = '700 12px Inter';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(String(idx + 1), sx, sy);
          }

          ctx.beginPath();
          ctx.arc(sx, sy, spawnR, 0, Math.PI * 2);
          if (isConditional) ctx.setLineDash([4, 3]);
          ctx.lineWidth = isTarget ? 3 : 2;
          ctx.strokeStyle = isTarget ? '#F5B942' : '#E2E8F0';
          ctx.stroke();
          ctx.restore();
        });
      }

      // 5. Animated flowing guide line + target beacon ring
      const hasPlayer =
        telemetry.mapId === map.id && telemetry.x != null && telemetry.y != null;
      if (guidedTarget) {
        const tx = toScreenX(guidedTarget.x);
        const ty = toScreenY(guidedTarget.y);

        // Pulsing gold beacon ring around guided target
        const pulse = 1 + 0.14 * Math.sin(ts / 260);
        const beaconR = (isChipoMode ? 26 : pinSize / 2 + 7) * pulse;
        ctx.save();
        ctx.beginPath();
        ctx.arc(tx, ty, beaconR, 0, Math.PI * 2);
        ctx.strokeStyle = '#F5B942';
        ctx.lineWidth = 2.5;
        ctx.shadowColor = 'rgba(245, 185, 66, 0.8)';
        ctx.shadowBlur = 12;
        ctx.stroke();
        ctx.restore();

        if (hasPlayer) {
          const px = toScreenX(telemetry.x!);
          const py = toScreenY(telemetry.y!);
          const [ex, ey] = clipGuideLine(px, py, tx, ty, w, h);
          const dist = Math.hypot(ex - px, ey - py);
          if (dist >= 10) {
            ctx.save();
            ctx.beginPath();
            ctx.moveTo(px, py);
            ctx.lineTo(ex, ey);
            ctx.strokeStyle = 'rgba(11, 16, 27, 0.72)';
            ctx.lineWidth = 4.5;
            ctx.stroke();

            ctx.beginPath();
            ctx.setLineDash([8, 6]);
            ctx.lineDashOffset = -(ts / 35) % 14;
            ctx.moveTo(px, py);
            ctx.lineTo(ex, ey);
            ctx.strokeStyle = '#F5B942';
            ctx.lineWidth = 2.4;
            ctx.stroke();

            // Arrowhead
            const ux = (ex - px) / dist;
            const uy = (ey - py) / dist;
            const head = Math.min(12, dist);
            ctx.setLineDash([]);
            ctx.beginPath();
            ctx.moveTo(ex, ey);
            ctx.lineTo(ex - head * ux + 5 * uy, ey - head * uy - 5 * ux);
            ctx.lineTo(ex - head * ux - 5 * uy, ey - head * uy + 5 * ux);
            ctx.closePath();
            ctx.fillStyle = '#F5B942';
            ctx.fill();
            ctx.restore();
          }
        }
      }

      // 6. Calibration landmarks
      if (calibrationOpen) {
        calibrationLandmarks.forEach((lm, idx) => {
          const sx = toScreenX(lm.to.x);
          const sy = toScreenY(lm.to.y);
          ctx.save();
          ctx.beginPath();
          ctx.arc(sx, sy, 11, 0, Math.PI * 2);
          ctx.fillStyle = '#F5B942';
          ctx.fill();
          ctx.strokeStyle = '#0B101B';
          ctx.lineWidth = 2;
          ctx.stroke();
          ctx.fillStyle = '#0B101B';
          ctx.font = '700 12px Inter';
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.fillText(String(idx + 1), sx, sy);
          ctx.restore();
        });
      }

      // 7. Player position & golden directional arrow
      if (hasPlayer) {
        const px = toScreenX(telemetry.x!);
        const py = toScreenY(telemetry.y!);
        ctx.save();
        if (telemetry.isFresh) {
          const wave = ((ts % 1800) / 1800);
          ctx.beginPath();
          ctx.arc(px, py, 10 + wave * 22, 0, Math.PI * 2);
          ctx.strokeStyle = `rgba(56, 189, 248, ${(1 - wave) * 0.55})`;
          ctx.lineWidth = 2;
          ctx.stroke();
        }
        if (telemetry.isFresh && telemetry.heading != null) {
          const ang = telemetry.heading;
          const cos = Math.cos(ang);
          const sin = Math.sin(ang);
          ctx.beginPath();
          ctx.moveTo(px + cos * 16, py + sin * 16);
          ctx.lineTo(px - cos * 9 - sin * 9, py - sin * 9 + cos * 9);
          ctx.lineTo(px - cos * 4, py - sin * 4);
          ctx.lineTo(px - cos * 9 + sin * 9, py - sin * 9 - cos * 9);
          ctx.closePath();
          ctx.fillStyle = '#F5B942';
          ctx.shadowColor = 'rgba(245, 185, 66, 0.75)';
          ctx.shadowBlur = 10;
          ctx.fill();
          ctx.strokeStyle = '#FFFBEB';
          ctx.lineWidth = 1.8;
          ctx.stroke();
        } else {
          ctx.beginPath();
          ctx.arc(px, py, 7, 0, Math.PI * 2);
          ctx.fillStyle = telemetry.isFresh ? '#38BDF8' : '#64748B';
          ctx.fill();
          ctx.strokeStyle = '#0B101B';
          ctx.lineWidth = 2.5;
          ctx.stroke();
        }
        ctx.restore();
      }

      ctx.restore();
      rafId = requestAnimationFrame(render);
    };

    rafId = requestAnimationFrame(render);
    return () => cancelAnimationFrame(rafId);
  }, [
    dataset,
    visiblePoints,
    activeArea,
    guidedTarget,
    selectedPointId,
    selectedSpawnPointId,
    selectedChipo,
    isChipoMode,
    chipoSpawns,
    pointProgress,
    telemetry,
    calibrationOpen,
    calibrationLandmarks,
    theme,
    assetTick,
  ]);

  const screenToWorld = (clientX: number, clientY: number) => {
    const rect = canvasRef.current!.getBoundingClientRect();
    const sx = clientX - rect.left;
    const sy = clientY - rect.top;
    const cam = cameraRef.current;
    return {
      x: cam.cx + (sx - rect.width / 2) / cam.zoom,
      y: cam.cy + (sy - rect.height / 2) / cam.zoom,
      sx,
      sy,
      w: rect.width,
      h: rect.height,
    };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0 || !dataset) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const cam = cameraRef.current;
    cam.dragging = true;
    cam.didDrag = false;
    cam.dragStartX = e.clientX;
    cam.dragStartY = e.clientY;
    cam.startCx = cam.cx;
    cam.startCy = cam.cy;
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const cam = cameraRef.current;
    if (!cam.dragging || !dataset) return;
    const dx = e.clientX - cam.dragStartX;
    const dy = e.clientY - cam.dragStartY;
    if (!cam.didDrag && Math.abs(dx) + Math.abs(dy) <= 4) return;
    cam.didDrag = true;
    setFollowPlayer(false);
    cam.cx = cam.startCx - dx / cam.zoom;
    cam.cy = cam.startCy - dy / cam.zoom;
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const cam = cameraRef.current;
    if (!cam.dragging) return;
    cam.dragging = false;
    if (cam.didDrag || !dataset) return;

    const { x, y } = screenToWorld(e.clientX, e.clientY);
    if (x < 0 || y < 0 || x >= dataset.map.width || y >= dataset.map.height) return;

    if (calibrationOpen && pendingMiniLandmark) {
      addCalibrationMapPoint(x, y);
      return;
    }

    // Chipo spawn picking
    if (isChipoMode && chipoSpawns.remaining.length > 0) {
      const hitRadius = 24 / cam.zoom;
      let best: MapPoint | null = null;
      let bestDist = hitRadius;
      for (const sp of chipoSpawns.remaining) {
        const d = Math.hypot(sp.x - x, sp.y - y);
        if (d < bestDist) {
          bestDist = d;
          best = sp;
        }
      }
      if (best) {
        selectSpawnPoint(best.id);
        return;
      }
    }

    // Normal marker picking
    const hitRadius = 20 / cam.zoom;
    let best: MapPoint | null = null;
    let bestDist = hitRadius;
    for (const p of visiblePoints) {
      const d = Math.hypot(p.x - x, p.y - y);
      if (d < bestDist) {
        bestDist = d;
        best = p;
      }
    }

    if (aerialPickMode) {
      if (best && pointEncounterKind(best)) {
        void togglePointAerial(best);
      }
      return;
    }

    selectPoint(best ? best.id : null);
  };

  const zoomAt = (factor: number, clientX?: number, clientY?: number) => {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || !dataset) return;
    const sx = clientX != null ? clientX - rect.left : rect.width / 2;
    const sy = clientY != null ? clientY - rect.top : rect.height / 2;
    const cam = cameraRef.current;
    const wxBefore = cam.cx + (sx - rect.width / 2) / cam.zoom;
    const wyBefore = cam.cy + (sy - rect.height / 2) / cam.zoom;
    cam.zoom = Math.max(0.05, Math.min(4.5, cam.zoom * factor));
    const wxAfter = cam.cx + (sx - rect.width / 2) / cam.zoom;
    const wyAfter = cam.cy + (sy - rect.height / 2) / cam.zoom;
    cam.cx += wxBefore - wxAfter;
    cam.cy += wyBefore - wyAfter;
  };

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    const factor = Math.pow(1.18, -e.deltaY / 120);
    zoomAt(factor, e.clientX, e.clientY);
  };

  const centerOnPlayer = () => {
    setFollowPlayer(true);
    if (telemetry.x != null && telemetry.y != null && telemetry.mapId === dataset?.map.id) {
      cameraRef.current.cx = telemetry.x;
      cameraRef.current.cy = telemetry.y;
      setAssetTick((t) => t + 1);
    }
    void locatePlayerNow(false);
  };

  return (
    <div ref={containerRef} className="relative w-full h-full overflow-hidden">
      <canvas
        ref={canvasRef}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onWheel={handleWheel}
        className={`w-full h-full block ${
          calibrationOpen && pendingMiniLandmark
            ? 'cursor-crosshair'
            : aerialPickMode
              ? 'cursor-cell'
              : 'cursor-grab active:cursor-grabbing'
        }`}
      />

      {/* Mode banner when picking aerial or calibration point */}
      {(aerialPickMode || (calibrationOpen && pendingMiniLandmark)) && (
        <div className="pointer-events-none absolute top-4 left-1/2 -translate-x-1/2 z-20 astral-glass px-4 py-2 rounded-full flex items-center gap-2 text-xs font-medium text-amber-700 dark:text-amber-300 border-amber-500/45">
          <Compass className="w-3.5 h-3.5 animate-spin" />
          {aerialPickMode
            ? '空中奇遇标注模式：点击地图上的奇遇图标即可切换「空」标记'
            : '请点击地图上与小地图刚选地标完全对应的同一固定点'}
        </div>
      )}

      {/* Bottom-right floating map controls (shifts clear of right inspector so buttons are never occluded) */}
      <div
        className={`absolute bottom-4 z-20 flex flex-col items-end gap-2 transition-[right] duration-200 ${
          inspectorOpen ? 'right-[332px]' : 'right-4'
        }`}
      >
        {layerMenuOpen && (
          <div className="astral-glass rounded-xl p-3 w-48 space-y-2 text-xs">
            <div className="font-semibold text-[var(--text-primary)]">地图叠加图层</div>
            <label className="flex items-center justify-between cursor-pointer py-1">
              <span className="text-[var(--text-secondary)]">显示 Wiki 基础小点</span>
              <input
                type="checkbox"
                checked={showWikiBasePoints}
                onChange={(e) => setShowWikiBasePoints(e.target.checked)}
                className="accent-sky-500"
              />
            </label>
            <label className="flex items-center justify-between cursor-pointer py-1">
              <span className="text-[var(--text-secondary)]">自动跟随角色视野</span>
              <input
                type="checkbox"
                checked={followPlayer}
                onChange={(e) => setFollowPlayer(e.target.checked)}
                className="accent-sky-500"
              />
            </label>
          </div>
        )}

        <div className="astral-glass rounded-2xl p-1.5 flex flex-col gap-1">
          <button
            onClick={() => zoomAt(1.3)}
            title="放大地图"
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-sky-500/15 text-[var(--text-primary)] transition cursor-pointer"
          >
            <Plus className="w-4 h-4" />
          </button>
          <button
            onClick={() => zoomAt(1 / 1.3)}
            title="缩小地图"
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-sky-500/15 text-[var(--text-primary)] transition cursor-pointer"
          >
            <Minus className="w-4 h-4" />
          </button>
          <div className="h-px bg-[var(--border-subtle)] mx-1.5" />
          <button
            onClick={centerOnPlayer}
            title="回到角色位置（若未定位则自动重新识别）"
            className={`w-9 h-9 rounded-xl flex items-center justify-center transition cursor-pointer ${
              followPlayer && telemetry.isFresh
                ? 'bg-sky-500/20 text-sky-600 dark:text-sky-300'
                : 'hover:bg-sky-500/15 text-[var(--text-primary)]'
            }`}
          >
            <LocateFixed className="w-4 h-4" />
          </button>
          <button
            onClick={() => setLayerMenuOpen((v) => !v)}
            title="图层选项"
            className={`w-9 h-9 rounded-xl flex items-center justify-center transition cursor-pointer ${
              layerMenuOpen
                ? 'bg-sky-500/20 text-sky-600 dark:text-sky-300'
                : 'hover:bg-sky-500/15 text-[var(--text-primary)]'
            }`}
          >
            <Layers className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Subtle top-left region / coordinate badge (matches classic mockup, never collides with bottom bar) */}
      {dataset && (
        <div className="pointer-events-none absolute left-3 top-3 z-10 astral-glass rounded-full px-3 py-1 flex items-center gap-1.5 text-xs text-[var(--text-secondary)] tabular-nums">
          <Crosshair className="w-3.5 h-3.5 text-sky-500 dark:text-sky-400" />
          <span className="font-semibold text-[var(--text-primary)]">{dataset.map.name}</span>
          {activeArea && <span className="text-teal-600 dark:text-teal-300">· {activeArea.name}</span>}
          {telemetry.x != null && telemetry.y != null && (
            <span className="text-[var(--text-muted)]">
              ({Math.round(telemetry.x)}, {Math.round(telemetry.y)})
            </span>
          )}
          {telemetry.activeAnchorName && (
            <span className="text-amber-600 dark:text-amber-300">
              · {telemetry.activeAnchorName}
            </span>
          )}
        </div>
      )}
    </div>
  );
};
