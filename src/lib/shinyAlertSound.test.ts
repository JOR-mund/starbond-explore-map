import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  playShinyAlertChime,
  resetShinyAudioContextForTest,
  shouldPlayShinySound,
} from '@/lib/shinyAlertSound';

describe('shouldPlayShinySound', () => {
  it('returns false when muted by default (soundEnabled = false) even in guidance mode on new active alert', () => {
    expect(
      shouldPlayShinySound({
        active: true,
        isNewAlert: true,
        soundEnabled: false,
        isGuidanceMode: true,
      }),
    ).toBe(false);
  });

  it('returns false when enabled in non-guidance modes (Explore / Chipo / Favorites / Sync)', () => {
    expect(
      shouldPlayShinySound({
        active: true,
        isNewAlert: true,
        soundEnabled: true,
        isGuidanceMode: false,
      }),
    ).toBe(false);
  });

  it('returns false for follow-up position updates (isNewAlert = false) even when enabled in guidance mode', () => {
    expect(
      shouldPlayShinySound({
        active: true,
        isNewAlert: false,
        soundEnabled: true,
        isGuidanceMode: true,
      }),
    ).toBe(false);
  });

  it('returns false when sighting is inactive (active = false)', () => {
    expect(
      shouldPlayShinySound({
        active: false,
        isNewAlert: true,
        soundEnabled: true,
        isGuidanceMode: true,
      }),
    ).toBe(false);
  });

  it('returns true ONLY when active && isNewAlert && soundEnabled && isGuidanceMode', () => {
    expect(
      shouldPlayShinySound({
        active: true,
        isNewAlert: true,
        soundEnabled: true,
        isGuidanceMode: true,
      }),
    ).toBe(true);
  });

  it('enforces exact truth table across all 16 boolean combinations', () => {
    const flags = [false, true];
    for (const active of flags) {
      for (const isNewAlert of flags) {
        for (const soundEnabled of flags) {
          for (const isGuidanceMode of flags) {
            const expected = active && isNewAlert && soundEnabled && isGuidanceMode;
            expect(
              shouldPlayShinySound({ active, isNewAlert, soundEnabled, isGuidanceMode }),
            ).toBe(expected);
          }
        }
      }
    }
  });
});

describe('playShinyAlertChime', () => {
  afterEach(() => {
    resetShinyAudioContextForTest();
    vi.unstubAllGlobals();
  });

  it('does not throw when Web Audio API is unavailable', () => {
    vi.stubGlobal('window', {});
    expect(() => playShinyAlertChime()).not.toThrow();
  });

  it('synthesizes the 4-note ascending crystal chime (C6->E6->G6->C7) via Web Audio API', () => {
    const createdFreqs: number[] = [];
    const started: number[] = [];
    const stopped: number[] = [];
    const resume = vi.fn().mockResolvedValue(undefined);

    class FakeAudioContext {
      state = 'suspended';
      currentTime = 1.0;
      destination = {};
      resume = resume;
      createOscillator() {
        return {
          type: 'sine',
          frequency: {
            setValueAtTime: (freq: number) => {
              createdFreqs.push(freq);
            },
          },
          connect: vi.fn(),
          start: (t: number) => started.push(t),
          stop: (t: number) => stopped.push(t),
        };
      }
      createGain() {
        return {
          gain: {
            setValueAtTime: vi.fn(),
            exponentialRampToValueAtTime: vi.fn(),
          },
          connect: vi.fn(),
        };
      }
    }

    vi.stubGlobal('window', { AudioContext: FakeAudioContext });
    playShinyAlertChime();

    expect(resume).toHaveBeenCalledTimes(1);
    // 4 base notes (C6, E6, G6, C7) + 4 shimmer overtones
    expect(createdFreqs).toContain(1046.5);
    expect(createdFreqs).toContain(1318.5);
    expect(createdFreqs).toContain(1568.0);
    expect(createdFreqs).toContain(2093.0);
    expect(started.length).toBe(8);
    expect(stopped.length).toBe(8);
    // Total chime finishes within ~0.65s from baseTime
    const maxStop = Math.max(...stopped);
    expect(maxStop - 1.01).toBeLessThanOrEqual(0.7);
  });
});
