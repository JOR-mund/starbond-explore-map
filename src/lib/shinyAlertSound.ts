export interface ShinySoundGateParams {
  isNewAlert: boolean;
  active: boolean;
  soundEnabled: boolean;
  isGuidanceMode: boolean;
}

/**
 * Pure gating rule for Shiny Chipo audio alerts:
 * Sound plays ONLY when:
 * 1. The sighting is currently active (`active === true`),
 * 2. It is a newly triggered alert (`isNewAlert === true`),
 * 3. The user explicitly unmuted shiny sound (`soundEnabled === true`, default muted!), AND
 * 4. The app is currently in Route Guidance mode (`isGuidanceMode === true`).
 * In all other modes (Explore / Chipo / Favorites / Sync), sightings are recorded silently.
 */
export function shouldPlayShinySound(params: ShinySoundGateParams): boolean {
  return Boolean(
    params.active && params.isNewAlert && params.soundEnabled && params.isGuidanceMode,
  );
}

interface WebAudioWindow {
  AudioContext?: typeof AudioContext;
  webkitAudioContext?: typeof AudioContext;
}

const CRYSTAL_CHIME_NOTES_HZ = [1046.5, 1318.5, 1568.0, 2093.0] as const; // C6 -> E6 -> G6 -> C7
const NOTE_STEP_SEC = 0.085;
const NOTE_DECAY_SEC = 0.36;

let sharedAudioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  const audioWin = window as unknown as WebAudioWindow;
  const Ctor = audioWin.AudioContext ?? audioWin.webkitAudioContext;
  if (typeof Ctor !== 'function') return null;

  if (sharedAudioCtx && sharedAudioCtx.state !== 'closed') {
    return sharedAudioCtx;
  }
  sharedAudioCtx = new Ctor();
  return sharedAudioCtx;
}

export function resetShinyAudioContextForTest(): void {
  sharedAudioCtx = null;
}

/**
 * Synthesizes a crisp, pleasant 4-note ascending crystal chime (C6 -> E6 -> G6 -> C7, ~0.65s total)
 * using pure Web Audio API. Fails silently if Web Audio is unavailable or autoplay-blocked.
 */
export function playShinyAlertChime(): void {
  try {
    const ctx = getAudioContext();
    if (!ctx) return;

    if (ctx.state === 'suspended' && typeof ctx.resume === 'function') {
      void ctx.resume().catch(() => {});
    }

    const baseTime = ctx.currentTime + 0.01;

    CRYSTAL_CHIME_NOTES_HZ.forEach((freq, idx) => {
      const start = baseTime + idx * NOTE_STEP_SEC;
      const peakTime = start + 0.014;
      const stopTime = start + NOTE_DECAY_SEC + 0.02;
      const peakGain = idx === CRYSTAL_CHIME_NOTES_HZ.length - 1 ? 0.16 : 0.13;

      // Primary pure crystal sine voice
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(freq, start);

      gain.gain.setValueAtTime(0.0001, start);
      gain.gain.exponentialRampToValueAtTime(peakGain, peakTime);
      gain.gain.exponentialRampToValueAtTime(0.0001, start + NOTE_DECAY_SEC);

      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(start);
      osc.stop(stopTime);

      // Gentle upper shimmer overtone (octave sparkle at low gain)
      const shimmer = ctx.createOscillator();
      const shimmerGain = ctx.createGain();
      shimmer.type = 'triangle';
      shimmer.frequency.setValueAtTime(freq * 2, start);

      shimmerGain.gain.setValueAtTime(0.0001, start);
      shimmerGain.gain.exponentialRampToValueAtTime(peakGain * 0.18, peakTime);
      shimmerGain.gain.exponentialRampToValueAtTime(0.0001, start + NOTE_DECAY_SEC * 0.72);

      shimmer.connect(shimmerGain);
      shimmerGain.connect(ctx.destination);
      shimmer.start(start);
      shimmer.stop(stopTime);
    });
  } catch {
    // Ignore Web Audio unavailability or autoplay policy errors
  }
}
