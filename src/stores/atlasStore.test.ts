import { describe, expect, it } from 'vitest';
import {
  getChipoSpawns,
  isPointCompleted,
  resolveActiveArea,
} from '@/stores/atlasStore';
import {
  pointEncounterKind,
  pointInArea,
  type ChipoSpecies,
  type ExplorationArea,
  type MapDataset,
  type MapPoint,
  type PointProgressRecord,
  type TrackingTelemetry,
} from '@/types/atlas';

const SAMPLE_AREA: ExplorationArea = {
  id: 101,
  name: '牧场原野',
  outline: [
    [0, 0],
    [100, 0],
    [100, 100],
    [0, 100],
  ],
};

function makePoint(overrides: Partial<MapPoint>): MapPoint {
  return {
    id: 'p1',
    name: '测试点位',
    x: 50,
    y: 50,
    markerType: 'chipo_puzzle',
    icon: 'ChipoPuzzle',
    feature: 'ChipoPuzzle',
    regionCounted: true,
    areaId: 101,
    teleportLandingId: null,
    keys: ['k1', 'k2'],
    chipoIds: [],
    conditionalChipos: [],
    sceneImage: null,
    landmark: null,
    storyCondition: null,
    ...overrides,
  };
}

function makeRecord(overrides: Partial<PointProgressRecord>): PointProgressRecord {
  return {
    mapId: 'tc-100000',
    pointKey: 'p1',
    status: 'manual',
    ignoreAutoComplete: false,
    isAerial: false,
    customLabel: null,
    customX: null,
    customY: null,
    customAngle: null,
    customScale: null,
    customTemplateB64: null,
    updatedAt: 1,
    ...overrides,
  };
}

describe('Atlas pure domain selectors', () => {
  it('checks point-in-polygon boundaries accurately', () => {
    expect(pointInArea(SAMPLE_AREA, 50, 50)).toBe(true);
    expect(pointInArea(SAMPLE_AREA, 150, 50)).toBe(false);
    expect(pointInArea(SAMPLE_AREA, -1, 20)).toBe(false);
  });

  it('resolves encounter completion by direct id or alias keys except chests/readings', () => {
    const puzzle = makePoint({ id: 'p-puzzle', icon: 'ChipoPuzzle', keys: ['alias-1'] });
    const chest = makePoint({ id: 'p-chest', icon: 'FixedChest', feature: 'None', keys: ['alias-1'] });

    const progress = {
      'alias-1': makeRecord({ pointKey: 'alias-1', status: 'automatic' }),
    };

    expect(isPointCompleted(puzzle, progress)).toBe(true);
    expect(isPointCompleted(chest, progress)).toBe(false);
    expect(pointEncounterKind(puzzle)).toBe('ChipoPuzzle');
    expect(pointEncounterKind(chest)).toBe('FixedChest');
  });

  it('resolves active subregion from follow telemetry or explicit id', () => {
    const dataset: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [SAMPLE_AREA],
      points: [],
    };
    const telemetry: TrackingTelemetry = {
      connected: true,
      gameStatus: 'ok',
      trackingActive: true,
      isFresh: true,
      isLoadingScreen: false,
      mapId: 'tc-100000',
      x: 42,
      y: 42,
      heading: 0,
      miniScale: 2,
      matchScore: 0.9,
      statusText: 'ok',
      activeAnchorName: null,
      activeAccountHash: null,
      accountVerified: false,
    };

    expect(resolveActiveArea(dataset, 'follow', telemetry)?.id).toBe(101);
    expect(resolveActiveArea(dataset, 'all', telemetry)).toBeNull();
    expect(resolveActiveArea(dataset, 101, { ...telemetry, isFresh: false })?.id).toBe(101);
  });

  it('computes Chipo spawn progression and falls back to habitat anchors', () => {
    const sp1 = makePoint({ id: 's1', x: 10, y: 10, chipoIds: ['500023'] });
    const sp2 = makePoint({ id: 's2', x: 20, y: 20, chipoIds: ['500023'] });
    const habAnchor = makePoint({ id: 'anchor-1', x: 30, y: 30, chipoIds: [] });

    const dataset: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [SAMPLE_AREA],
      points: [sp1, sp2, habAnchor],
    };

    const speciesWithSpawns: ChipoSpecies = {
      id: '500023',
      number: '12',
      name: '苗鸡',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: ['tc-100000'],
      habitats: [],
      portrait: null,
    };
    const direct = getChipoSpawns(dataset, speciesWithSpawns, SAMPLE_AREA, ['s1']);
    expect(direct.habitatOnly).toBe(false);
    expect(direct.all.map((p) => p.id)).toEqual(['s1', 's2']);
    expect(direct.remaining.map((p) => p.id)).toEqual(['s2']);

    const habitatSpecies: ChipoSpecies = {
      id: '500999',
      number: '99',
      name: '栖息奇波',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: [],
      habitats: [{ map: 'tc-100000', anchor: 'anchor-1' }],
      portrait: null,
    };
    const hab = getChipoSpawns(dataset, habitatSpecies, SAMPLE_AREA, []);
    expect(hab.habitatOnly).toBe(true);
    expect(hab.all.map((p) => p.id)).toEqual(['anchor-1']);
  });
});
