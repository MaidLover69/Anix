export type SoundMode = 'normal' | 'dialogue' | 'night';
export const SOUND_MODES: readonly SoundMode[] = ['normal', 'dialogue', 'night'];

/**
 * The saved sound choice. `legacy` is the value of the old "Dialogue boost" switch
 * (`normal` or `boost`), used until a choice is made in the new control.
 */
export function migrateSoundMode(saved: string | null, legacy: string | null): SoundMode {
  if ((SOUND_MODES as readonly string[]).includes(saved ?? '')) return saved as SoundMode;
  return legacy === 'boost' ? 'dialogue' : 'normal';
}

/** The preset sent to embedded mpv (`embedded_mpv::AudioPreset`). */
export function mpvPreset(mode: SoundMode): 'none' | 'dialogue' | 'night' {
  return mode === 'normal' ? 'none' : mode;
}

/** The web player has one compressor (the dialogue boost); Night is mpv only. */
export function webBoost(mode: SoundMode): boolean {
  return mode === 'dialogue';
}
