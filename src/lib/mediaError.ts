/** Reading the web player's media errors: WebKit reports a lost sound server as a network error. */

/** True when a media error's message comes from the sound output (PulseAudio, PipeWire, ALSA), not the stream. */
export function isSoundOutputFailure(message: string | null | undefined): boolean {
  return /\bpa_[a-z_]+\(|pulseaudio|pipewire|alsa|audio ?sink/i.test(message ?? '');
}
