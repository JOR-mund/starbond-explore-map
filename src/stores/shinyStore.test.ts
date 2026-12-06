import { beforeEach, describe, expect, it, vi } from 'vitest';
import { atlasApi } from '@/lib/ipc';
import {
  MAX_SHINY_HISTORY,
  resetShinyStoreForTest,
  SHINY_SOUND_STORAGE_KEY,
  useShinyStore,
} from '@/stores/shinyStore';
import type { ShinySightingEvent } from '@/types/atlas';

function makeSighting(overrides: Partial<ShinySightingEvent> = {}): ShinySightingEvent {
  return {
    id: 'shiny-1',
    active: true,
    isNewAlert: true,
    channel: 'minimap',
    confidence: 0.94,
    mapId: 'tc-100000',
    worldX: 3820,
    worldY: 7410,
    minimapDx: 28,
    minimapDy: 22,
    compassDir: '东南',
    distanceMeters: 52,
    worldScreenX: null,
    worldScreenY: null,
    detectedAtMs: 1700000000000,
    lastSeenMs: 1700000000500,
    ...overrides,
  };
}

describe('useShinyStore', () => {
  beforeEach(() => {
    resetShinyStoreForTest();
    vi.restoreAllMocks();
  });

  it('defaults to MUTED (soundEnabled = false), radarEnabled = true, and world3dPrecheckMode = on_demand', () => {
    const st = useShinyStore.getState();
    expect(st.soundEnabled).toBe(false);
    expect(st.radarEnabled).toBe(true);
    expect(st.world3dPrecheckMode).toBe('on_demand');
    expect(st.activeSighting).toBeNull();
    expect(st.history).toEqual([]);
  });

  it('hydrates world3dPrecheckMode (always_3d / on_demand) and falls back to on_demand for legacy payloads', async () => {
    const getSpy = vi.spyOn(atlasApi, 'getShinyRadarState');

    getSpy.mockResolvedValueOnce({
      enabled: true,
      activeSighting: null,
      world3dPrecheckMode: 'always_3d',
    });
    await useShinyStore.getState().initShinyRadar();
    expect(useShinyStore.getState().world3dPrecheckMode).toBe('always_3d');

    getSpy.mockResolvedValueOnce({
      enabled: true,
      activeSighting: null,
      world3dPrecheckMode: 'on_demand',
    });
    await useShinyStore.getState().initShinyRadar();
    expect(useShinyStore.getState().world3dPrecheckMode).toBe('on_demand');

    // Switch to always_3d again, then simulate legacy payload missing world3dPrecheckMode
    getSpy.mockResolvedValueOnce({
      enabled: true,
      activeSighting: null,
      world3dPrecheckMode: 'always_3d',
    });
    await useShinyStore.getState().initShinyRadar();
    expect(useShinyStore.getState().world3dPrecheckMode).toBe('always_3d');

    getSpy.mockResolvedValueOnce({
      enabled: true,
      activeSighting: null,
    });
    await useShinyStore.getState().initShinyRadar();
    expect(useShinyStore.getState().world3dPrecheckMode).toBe('on_demand');
  });

  it('stays silent when muted even on a brand-new alert in guidance mode, while still recording history', () => {
    const onPlaySound = vi.fn();
    useShinyStore.getState().applySightingEvent(makeSighting(), {
      isGuidanceMode: true,
      mapName: '新芽山谷',
      areaName: '倚风林地',
      onPlaySound,
    });

    const st = useShinyStore.getState();
    expect(onPlaySound).not.toHaveBeenCalled();
    expect(st.activeSighting?.id).toBe('shiny-1');
    expect(st.history).toHaveLength(1);
    expect(st.history[0]).toMatchObject({
      id: 'shiny-1',
      mapId: 'tc-100000',
      mapName: '新芽山谷',
      areaName: '倚风林地',
      worldX: 3820,
      worldY: 7410,
      compassDir: '东南',
      distanceMeters: 52,
      channel: 'minimap',
    });
  });

  it('silently records sightings in non-guidance modes (Explore / Chipo / Favorites / Sync) even when sound is enabled', () => {
    const onPlaySound = vi.fn();
    expect(useShinyStore.getState().toggleSoundEnabled()).toBe(true);

    useShinyStore.getState().applySightingEvent(makeSighting({ id: 'shiny-explore' }), {
      isGuidanceMode: false,
      mapName: '新芽山谷',
      areaName: '晨露坡',
      onPlaySound,
    });

    const st = useShinyStore.getState();
    expect(st.soundEnabled).toBe(true);
    expect(onPlaySound).not.toHaveBeenCalled();
    expect(st.activeSighting?.id).toBe('shiny-explore');
    expect(st.history).toHaveLength(1);
    expect(st.history[0].id).toBe('shiny-explore');
  });

  it('plays sound ONLY when soundEnabled = true, isGuidanceMode = true, and isNewAlert = true', () => {
    const onPlaySound = vi.fn();
    useShinyStore.getState().toggleSoundEnabled();

    // New alert in guidance mode -> plays sound once
    useShinyStore.getState().applySightingEvent(makeSighting({ id: 'shiny-g1', isNewAlert: true }), {
      isGuidanceMode: true,
      mapName: '新芽山谷',
      onPlaySound,
    });
    expect(onPlaySound).toHaveBeenCalledTimes(1);

    // Subsequent live coordinate update (isNewAlert = false) -> does NOT replay sound
    useShinyStore.getState().applySightingEvent(
      makeSighting({
        id: 'shiny-g1',
        isNewAlert: false,
        distanceMeters: 38,
        lastSeenMs: 1700000002000,
      }),
      {
        isGuidanceMode: true,
        mapName: '新芽山谷',
        onPlaySound,
      },
    );
    expect(onPlaySound).toHaveBeenCalledTimes(1);
  });

  it('deduplicates history entries by id and refines coordinates / channel when minimap locks on after world3d', () => {
    useShinyStore.getState().applySightingEvent(
      makeSighting({
        id: 'shiny-refine',
        channel: 'world3d',
        worldX: null,
        worldY: null,
        compassDir: null,
        distanceMeters: null,
        worldScreenX: 960,
        worldScreenY: 480,
        detectedAtMs: 1700000010000,
      }),
      {
        isGuidanceMode: false,
        mapName: '新芽山谷',
        areaName: '倚风林地',
      },
    );

    useShinyStore.getState().applySightingEvent(
      makeSighting({
        id: 'shiny-refine',
        isNewAlert: false,
        channel: 'minimap',
        worldX: 4120,
        worldY: 6990,
        compassDir: '东北',
        distanceMeters: 44,
        detectedAtMs: 1700000012000,
      }),
      {
        isGuidanceMode: false,
        mapName: '新芽山谷',
        areaName: '倚风林地',
      },
    );

    const { history } = useShinyStore.getState();
    expect(history).toHaveLength(1);
    expect(history[0]).toMatchObject({
      id: 'shiny-refine',
      channel: 'both',
      worldX: 4120,
      worldY: 6990,
      compassDir: '东北',
      distanceMeters: 44,
      detectedAtMs: 1700000010000, // original detection timestamp preserved
    });
  });

  it('clears activeSighting on active: false while keeping recorded history intact', () => {
    const sighting = makeSighting({ id: 'shiny-clear' });
    useShinyStore.getState().applySightingEvent(sighting, {
      isGuidanceMode: false,
      mapName: '新芽山谷',
    });
    expect(useShinyStore.getState().activeSighting?.id).toBe('shiny-clear');

    useShinyStore.getState().applySightingEvent(
      { ...sighting, active: false, isNewAlert: false },
      { isGuidanceMode: true, mapName: '新芽山谷' },
    );

    const st = useShinyStore.getState();
    expect(st.activeSighting).toBeNull();
    expect(st.history).toHaveLength(1);
  });

  it('caps discovery history at 50 entries newest-first and clears cleanly', () => {
    for (let i = 1; i <= 60; i++) {
      useShinyStore.getState().applySightingEvent(
        makeSighting({
          id: `shiny-${i}`,
          detectedAtMs: 1700000000000 + i * 1000,
        }),
        { isGuidanceMode: false, mapName: '新芽山谷' },
      );
    }

    const st = useShinyStore.getState();
    expect(st.history).toHaveLength(MAX_SHINY_HISTORY);
    expect(st.history[0].id).toBe('shiny-60');
    expect(st.history[MAX_SHINY_HISTORY - 1].id).toBe('shiny-11');

    useShinyStore.getState().clearHistory();
    expect(useShinyStore.getState().history).toEqual([]);
  });

  it('supports banner dismissal for current sighting and re-displays on next sighting', () => {
    useShinyStore.getState().applySightingEvent(makeSighting({ id: 's-a' }), {
      isGuidanceMode: false,
      mapName: '新芽山谷',
    });
    useShinyStore.getState().dismissBanner();
    expect(useShinyStore.getState().dismissedSightingId).toBe('s-a');

    // Follow-up update of same sighting keeps banner dismissed
    useShinyStore.getState().applySightingEvent(
      makeSighting({ id: 's-a', isNewAlert: false, distanceMeters: 30 }),
      { isGuidanceMode: false, mapName: '新芽山谷' },
    );
    expect(useShinyStore.getState().dismissedSightingId).toBe('s-a');

    // New sighting clears dismissed state
    useShinyStore.getState().applySightingEvent(makeSighting({ id: 's-b', isNewAlert: true }), {
      isGuidanceMode: false,
      mapName: '新芽山谷',
    });
    expect(useShinyStore.getState().dismissedSightingId).toBeNull();
  });

  it('persists sound preference in localStorage and syncs radar toggle via atlasApi', async () => {
    const storeMap = new Map<string, string>();
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => storeMap.get(k) ?? null,
      setItem: (k: string, v: string) => storeMap.set(k, v),
      removeItem: (k: string) => storeMap.delete(k),
    });

    expect(useShinyStore.getState().toggleSoundEnabled()).toBe(true);
    expect(storeMap.get(SHINY_SOUND_STORAGE_KEY)).toBe('true');

    expect(useShinyStore.getState().toggleSoundEnabled()).toBe(false);
    expect(storeMap.get(SHINY_SOUND_STORAGE_KEY)).toBe('false');

    const spy = vi.spyOn(atlasApi, 'setShinyRadarEnabled').mockResolvedValue(false);
    useShinyStore.getState().applySightingEvent(makeSighting({ id: 's-active' }), {
      isGuidanceMode: false,
      mapName: '新芽山谷',
    });
    const applied = await useShinyStore.getState().toggleRadarEnabled();
    expect(spy).toHaveBeenCalledWith(false);
    expect(applied).toBe(false);
    expect(useShinyStore.getState().radarEnabled).toBe(false);
    expect(useShinyStore.getState().activeSighting).toBeNull();

    vi.unstubAllGlobals();
  });

  it('[v3.2.2 perf] keeps history array reference stable on sub-3m coordinate wobbles while updating on >= 3m or metadata changes', () => {
    useShinyStore.getState().applySightingEvent(
      makeSighting({ id: 'shiny-wobble', distanceMeters: 50, worldX: 3820, worldY: 7410 }),
      { isGuidanceMode: false, mapName: '新芽山谷', areaName: '倚风林地' },
    );
    const initialHistory = useShinyStore.getState().history;

    // Sub-3m wobble (50 -> 51.8m) with identical map/area/channel/compassDir keeps history ref stable
    useShinyStore.getState().applySightingEvent(
      makeSighting({
        id: 'shiny-wobble',
        isNewAlert: false,
        distanceMeters: 51.8,
        worldX: 3822,
        worldY: 7411,
      }),
      { isGuidanceMode: false, mapName: '新芽山谷', areaName: '倚风林地' },
    );
    expect(useShinyStore.getState().history).toBe(initialHistory);
    expect(useShinyStore.getState().activeSighting?.distanceMeters).toBe(51.8);

    // Distance change >= 3m (50 -> 46m) clones and updates history cleanly
    useShinyStore.getState().applySightingEvent(
      makeSighting({
        id: 'shiny-wobble',
        isNewAlert: false,
        distanceMeters: 46,
        worldX: 3835,
        worldY: 7420,
      }),
      { isGuidanceMode: false, mapName: '新芽山谷', areaName: '倚风林地' },
    );
    expect(useShinyStore.getState().history).not.toBe(initialHistory);
    expect(useShinyStore.getState().history[0].distanceMeters).toBe(46);
  });
});
