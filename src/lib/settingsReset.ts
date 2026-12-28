/** "Reset this section": which saved settings each Settings section owns (never accounts, plugins, data or downloads). */
export const SECTION_RESET_KEYS: Readonly<Record<string, readonly string[]>> = {
  appearance: [
    'theme', 'use_system_accent', 'accent_color', 'contrast', 'ui_size', 'ui_zoom', 'background_art', 'time_format',
    'blur_unwatched_art', 'window_buttons', 'playful_touches', 'meme_mode', 'fewer_effects', 'home_row_order', 'home_rows_hidden',
  ],
  // player_engine is left out: a switch needs the restart and Keep/Switch back steps.
  playback: [
    'autoplay', 'skip_intro', 'skip_outro', 'prefer_dub', 'external_player', 'streaming_resolution', 'default_playback_speed',
    'hwdec_mode', 'player_buffer_mb', 'player_readahead_secs', 'player_disk_cache', 'player_disk_cache_mb', 'corner_player',
  ],
  // shortcuts has its own reset buttons.
  sources: [
    'preferred_provider', 'provider_order', 'hide_adult_content', 'preferred_sub_languages', 'preferred_dub_languages',
    'subtitle_variant_preference', 'only_preferred_languages', 'one_entry_per_series',
  ],
  downloads: ['download_quality', 'max_parallel_downloads', 'download_speed_limit_kbps', 'download_all_subtitles', 'download_ahead', 'download_ahead_keep_free_gb', 'delete_after_watching'],
  system: ['minimize_to_tray', 'start_with_desktop', 'start_page', 'image_cache_mb'],
  network: ['doh_mode', 'doh_provider', 'catalogue_source'],
  notifications: ['release_notifications', 'release_check_hours', 'background_alerts'],
};

/** The section's keys back at their defaults; a key with no default is `undefined`, which the save leaves out of the file. */
export function resetChanges(section: string, defaults: Record<string, unknown>): Record<string, unknown> | null {
  const keys = SECTION_RESET_KEYS[section];
  if (!keys) return null;
  return Object.fromEntries(keys.map((key) => [key, defaults[key] === undefined ? undefined : structuredClone(defaults[key])]));
}
