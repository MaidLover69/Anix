import React from 'react';
import { t } from '../../i18n';
import type { PluginSubtitles } from '../../types';

/** How a plugin's subtitles come, by its manifest: burned into the video, soft, or both. */

/** The words for a subtitle kind, as the badge and the Settings › Plugins group headings say them. */
export function subtitleKindLabel(kind: PluginSubtitles | null): string {
  if (kind === 'hard') return t('languages.burntInSubtitles');
  if (kind === 'soft') return t('languages.switchableSubtitles');
  if (kind === 'both') return t('settings.pluginSubsBoth');
  return t('settings.pluginSubsUnknown');
}

/** A small badge next to a plugin's name; nothing when the kind is not known. */
export const SubtitleBadge: React.FC<{ kind: PluginSubtitles | null | undefined }> = ({ kind }) =>
  kind ? (
    <span className="inline-flex flex-shrink-0 items-center rounded-sm bg-ink/[0.06] px-1.5 py-0.5 text-[11px] font-semibold leading-[14px] text-text-secondary">
      {subtitleKindLabel(kind)}
    </span>
  ) : null;
