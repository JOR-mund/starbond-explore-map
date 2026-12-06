import { describe, expect, it } from 'vitest';
import {
  canQuickCompleteTarget,
  resolveActionableExploreTarget,
  resolveGuidedTarget,
} from '@/lib/targetSelection';
import type {
  ChipoSpecies,
  EncounterKind,
  MapDataset,
  MapPoint,
  PointProgressRecord,
} from '@/types/atlas';

const ENABLED_ALL: Record<EncounterKind, boolean> = {
  ChipoPuzzle: true,
  ExplorationChallenge: true,
  Umi: true,
  Astraxiom: true,
  FixedChest: true,
  Reading: true,
};

function makePoint(overrides: Partial<MapPoint>): MapPoint {
  return {
    id: 'p1',
    name: '测试点位',
    markerType: 'chipo_puzzle',
    keys: ['p1'],
    x: 100,
    y: 100,
    feature: 'ChipoPuzzle',
    icon: 'ChipoPuzzle',
    regionCounted: true,
    areaId: 101,
    teleportLandingId: null,
    chipoIds: [],
    conditionalChipos: [],
    storyCondition: null,
    sceneImage: null,
    landmark: null,
    ...overrides,
  };
}

function makeProgress(overrides: Partial<PointProgressRecord>): PointProgressRecord {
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

function makeDataset(points: MapPoint[], mapId = 'tc-100000'): MapDataset {
  return {
    map: {
      id: mapId,
      name: mapId,
      width: 8000,
      height: 8000,
      minZoom: 2,
      maxZoom: 6,
      overviewImage: null,
      tileGrid: null,
      tileUrl: null,
    },
    areas: [],
    points,
  };
}

describe('targetSelection pure helpers (P1-D5 & P1-D7)', () => {
  it('prefers uncompleted encounter selectedPoint, but falls back to guidedTarget for teleports or completed points', () => {
    const encounterA = makePoint({ id: 'enc-a', name: '解谜 A' });
    const encounterB = makePoint({ id: 'enc-b', name: '解谜 B', keys: ['alias-b'] });
    const teleport = makePoint({
      id: 'tp-1',
      name: '星脉传送点',
      feature: 'StarNode',
      icon: 'StarNode',
    });
    const baseWiki = makePoint({
      id: 'wiki-1',
      name: '普通地标',
      feature: 'None',
      icon: 'None',
    });

    // Uncompleted encounter selected -> preferred
    expect(resolveActionableExploreTarget(encounterB, encounterA, {})?.id).toBe('enc-b');
    expect(
      canQuickCompleteTarget({
        isChipoMode: false,
        activeTarget: encounterB,
        guidedChipoHabitatOnly: false,
        pointProgress: {},
      }),
    ).toBe(true);

    // Teleport selected -> falls back to guidedTarget encounterA
    expect(resolveActionableExploreTarget(teleport, encounterA, {})?.id).toBe('enc-a');
    expect(
      canQuickCompleteTarget({
        isChipoMode: false,
        activeTarget: teleport,
        guidedChipoHabitatOnly: false,
        pointProgress: {},
      }),
    ).toBe(false);

    // Wiki base point selected -> falls back to guidedTarget encounterA
    expect(resolveActionableExploreTarget(baseWiki, encounterA, {})?.id).toBe('enc-a');

    // Completed encounter selected (via alias key) -> falls back to guidedTarget encounterA
    const progress = {
      'alias-b': makeProgress({ pointKey: 'alias-b', status: 'automatic' }),
    };
    expect(resolveActionableExploreTarget(encounterB, encounterA, progress)?.id).toBe('enc-a');
    expect(resolveActionableExploreTarget(encounterB, null, progress)).toBeNull();
    expect(
      canQuickCompleteTarget({
        isChipoMode: false,
        activeTarget: encounterB,
        guidedChipoHabitatOnly: false,
        pointProgress: progress,
      }),
    ).toBe(false);
  });

  it('tracks guidedChipoHabitatOnly and blocks quick-complete for habitat-only Chipo anchors', () => {
    const habAnchor = makePoint({
      id: 'anchor-hab',
      name: '栖息传送锚点',
      x: 3000,
      y: 3000,
      feature: 'StarNode',
      icon: 'StarNode',
      chipoIds: [],
    });
    const realSpawn = makePoint({
      id: 'spawn-1',
      name: '刷怪点 1',
      x: 3200,
      y: 3200,
      feature: 'None',
      icon: 'None',
      chipoIds: ['500023'],
    });
    const dataset = makeDataset([habAnchor, realSpawn]);

    const habSpecies: ChipoSpecies = {
      id: '500999',
      name: '栖息奇波',
      number: '99',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: [],
      habitats: [{ map: 'tc-100000', anchor: 'anchor-hab' }],
      portrait: null,
    };
    const spawnSpecies: ChipoSpecies = {
      id: '500023',
      name: '苗鸡',
      number: '12',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: ['tc-100000'],
      habitats: [],
      portrait: null,
    };

    const habRes = resolveGuidedTarget({
      dataset,
      isChipoMode: true,
      navSection: 'chipo',
      selectedChipo: habSpecies,
      chipoAllRegions: false,
      activeArea: null,
      chipoCompletedRoutes: {},
      selectedSpawnPointId: null,
      telemetry: { mapId: 'tc-100000', x: 3000, y: 3000 },
      guideNearest: true,
      enabledKinds: ENABLED_ALL,
      pointProgress: {},
      onlyAerial: false,
    });
    expect(habRes.guidedTarget?.id).toBe('anchor-hab');
    expect(habRes.guidedChipoHabitatOnly).toBe(true);
    expect(
      canQuickCompleteTarget({
        isChipoMode: true,
        activeTarget: habRes.guidedTarget,
        guidedChipoHabitatOnly: habRes.guidedChipoHabitatOnly,
        pointProgress: {},
      }),
    ).toBe(false);

    const spawnRes = resolveGuidedTarget({
      dataset,
      isChipoMode: true,
      navSection: 'chipo',
      selectedChipo: spawnSpecies,
      chipoAllRegions: false,
      activeArea: null,
      chipoCompletedRoutes: {},
      selectedSpawnPointId: null,
      telemetry: { mapId: 'tc-100000', x: 3000, y: 3000 },
      guideNearest: true,
      enabledKinds: ENABLED_ALL,
      pointProgress: {},
      onlyAerial: false,
    });
    expect(spawnRes.guidedTarget?.id).toBe('spawn-1');
    expect(spawnRes.guidedChipoHabitatOnly).toBe(false);
    expect(
      canQuickCompleteTarget({
        isChipoMode: true,
        activeTarget: spawnRes.guidedTarget,
        guidedChipoHabitatOnly: spawnRes.guidedChipoHabitatOnly,
        pointProgress: {},
      }),
    ).toBe(true);
  });

  it('ignores cross-map telemetry coordinates when choosing nearest Explore or Chipo target', () => {
    const cornerPoint = makePoint({
      id: 'corner',
      name: '角落点',
      x: 50,
      y: 50,
      chipoIds: ['500023'],
    });
    const centerPoint = makePoint({
      id: 'center',
      name: '中心点',
      x: 4010,
      y: 4010,
      chipoIds: ['500023'],
    });
    const dataset = makeDataset([centerPoint, cornerPoint], 'tc-101000');

    // Same-map telemetry at (40, 40) picks cornerPoint
    const sameMapExplore = resolveGuidedTarget({
      dataset,
      isChipoMode: false,
      navSection: 'explore',
      selectedChipo: null,
      chipoAllRegions: false,
      activeArea: null,
      chipoCompletedRoutes: {},
      selectedSpawnPointId: null,
      telemetry: { mapId: 'tc-101000', x: 40, y: 40 },
      guideNearest: true,
      enabledKinds: ENABLED_ALL,
      pointProgress: {},
      onlyAerial: false,
    });
    expect(sameMapExplore.guidedTarget?.id).toBe('corner');

    // Cross-map telemetry from tc-100000 at (40, 40) MUST NOT contaminate tc-101000 (falls back to map center 4000,4000 -> centerPoint)
    const crossMapExplore = resolveGuidedTarget({
      dataset,
      isChipoMode: false,
      navSection: 'explore',
      selectedChipo: null,
      chipoAllRegions: false,
      activeArea: null,
      chipoCompletedRoutes: {},
      selectedSpawnPointId: null,
      telemetry: { mapId: 'tc-100000', x: 40, y: 40 },
      guideNearest: true,
      enabledKinds: ENABLED_ALL,
      pointProgress: {},
      onlyAerial: false,
    });
    expect(crossMapExplore.guidedTarget?.id).toBe('center');

    // Chipo mode cross-map telemetry also ignores other-map (40, 40) so original order (centerPoint first) is preserved
    const species: ChipoSpecies = {
      id: '500023',
      name: '苗鸡',
      number: '12',
      rewardGoal: 5,
      regions: ['tc-101000'],
      spawnRegions: ['tc-101000'],
      habitats: [],
      portrait: null,
    };
    const crossMapChipo = resolveGuidedTarget({
      dataset,
      isChipoMode: true,
      navSection: 'chipo',
      selectedChipo: species,
      chipoAllRegions: false,
      activeArea: null,
      chipoCompletedRoutes: {},
      selectedSpawnPointId: null,
      telemetry: { mapId: 'tc-100000', x: 40, y: 40 },
      guideNearest: true,
      enabledKinds: ENABLED_ALL,
      pointProgress: {},
      onlyAerial: false,
    });
    expect(crossMapChipo.guidedTarget?.id).toBe('center');
  });
});
