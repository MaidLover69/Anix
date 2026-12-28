import React, { useEffect, useState } from 'react';
import { Info } from 'lucide-react';
import { CustomSelect } from '../CustomSelect';
import { Chip } from '../ui/Chip';
import { Switch } from '../ui/Switch';
import { Meme } from '../meme/Meme';
import { mediaFormatLabel } from '../library/format';
import { CycleChip, cycleState } from './CycleChip';
import { TagPicker } from './TagPicker';
import { EPISODE_LABELS, FORMATS, GENRES, genreLabel, seasonOptions, statusOptions, yearOptions } from './options';
import {
  bucketOf, cycleValue, EPISODE_BUCKETS, searchFromParams, setEpisodes, setYears, toggleValue, withParams,
} from '../../lib/discoverView';
import { hidesWatched } from '../../lib/discoverFilters';
import { useOfflineStatus } from '../../hooks/useSystem';
import { t } from '../../i18n';

interface FilterPanelProps {
  params: URLSearchParams;
  onChange: (next: (params: URLSearchParams) => URLSearchParams) => void;
}

const Section: React.FC<{ title: string; badge?: React.ReactNode; children: React.ReactNode }> = ({ title, badge, children }) => (
  <div role="group" aria-label={title} className="flex flex-col gap-2">
    <p className="flex items-center gap-2 text-xs font-semibold text-text-primary">
      {title}
      {badge}
    </p>
    {children}
  </div>
);

export const FilterPanel: React.FC<FilterPanelProps> = ({ params, onChange }) => {
  const search = searchFromParams(params);
  const query = params.get('q') ?? '';
  const formats = params.getAll('format');
  const year = String(search.year ?? '');
  const from = String(search.yearFrom ?? year);
  const to = String(search.yearTo ?? year);
  const score = String(search.minScore ?? '');
  const studio = search.studio ?? '';
  const [studioText, setStudioText] = useState(studio);
  useEffect(() => setStudioText(studio), [studio]); // the URL changed (back button, a chip)

  const set = (key: string, value: string) => onChange((p) => withParams(p, { [key]: value }));
  // Only a choice that differs from the default is kept in the URL (and so per tab).
  const setHideWatched = (on: boolean) => set('unwatched', on === hidesWatched(null, query) ? '' : on ? '1' : '0');
  const commitStudio = (value: string) => value.trim() !== studio && set('studio', value.trim());

  // A fallback catalogue cannot search with these; it only narrows each page it returns.
  const { fallback } = useOfflineStatus();
  const anilistOnly = fallback ? (
    <span
      title={t('discover.anilistOnlyHint', { source: fallback })}
      className="rounded-sm bg-state-warning/15 px-1.5 py-0.5 text-[11px] font-medium text-state-warning"
    >
      {t('discover.anilistOnly')}
    </span>
  ) : null;

  const scores = [90, 80, 70, 60, 50];
  if (score && !scores.includes(Number(score))) scores.push(Number(score));

  return (
    <div className="flex flex-col gap-5">
      <label className="flex cursor-pointer items-center justify-between gap-3 text-[13px] text-text-secondary">
        {t('discover.hideWatched')}
        <Switch checked={hidesWatched(params.get('unwatched'), query)} onChange={setHideWatched} />
      </label>
      <label className="-mt-2 flex cursor-pointer items-center justify-between gap-3 text-[13px] text-text-secondary">
        {t('discover.notInList')}
        <Switch checked={params.get('mine') === '0'} onChange={(on) => set('mine', on ? '0' : '')} />
      </label>

      <Section title={t('discover.genres')} badge={search.excludeGenres && anilistOnly}>
        <p className="flex items-center gap-1.5 text-xs text-text-muted">
          <Info aria-hidden="true" className="h-3.5 w-3.5 flex-shrink-0" />
          <Meme spot="genres" plain={t('discover.genresHint')} />
        </p>
        <div className="flex flex-wrap gap-1.5">
          {GENRES.map((genre) => (
            <CycleChip
              key={genre}
              label={genreLabel(genre)}
              state={cycleState(genre, search.genres, search.excludeGenres)}
              onClick={() => onChange((p) => cycleValue(p, 'genre', 'xgenre', genre))}
            />
          ))}
        </div>
      </Section>

      <Section title={t('discover.themes')} badge={anilistOnly}>
        <TagPicker wanted={search.tags} leftOut={search.excludeTags} onCycle={(tag) => onChange((p) => cycleValue(p, 'tag', 'xtag', tag))} />
      </Section>

      <Section title={t('discover.format')}>
        <div className="flex flex-wrap gap-1.5">
          {FORMATS.map((format) => (
            <Chip key={format} selected={formats.includes(format)} onClick={() => onChange((p) => toggleValue(p, 'format', format))}>
              {mediaFormatLabel(format)}
            </Chip>
          ))}
        </div>
      </Section>

      <Section title={t('discover.status')}>
        <CustomSelect aria-label={t('discover.status')} value={search.status ?? ''} onChange={(v) => set('status', v)} options={statusOptions()} />
      </Section>
      <Section title={t('discover.season')} badge={search.season && anilistOnly}>
        <CustomSelect aria-label={t('discover.season')} value={search.season ?? ''} onChange={(v) => set('season', v)} options={seasonOptions()} />
      </Section>
      <Section title={t('discover.year')} badge={(year || from || to) && anilistOnly}>
        <div className="flex items-center gap-2">
          <CustomSelect
            aria-label={t('discover.yearFrom')}
            className="min-w-0 flex-1"
            value={from}
            onChange={(v) => onChange((p) => setYears(p, v, to))}
            options={yearOptions(t('discover.anyYear'), from)}
          />
          <span aria-hidden="true" className="text-text-muted">–</span>
          <CustomSelect
            aria-label={t('discover.yearTo')}
            className="min-w-0 flex-1"
            value={to}
            onChange={(v) => onChange((p) => setYears(p, from, v))}
            options={yearOptions(t('discover.anyYear'), to)}
          />
        </div>
      </Section>
      <Section title={t('discover.episodes')} badge={(search.minEpisodes || search.maxEpisodes) && anilistOnly}>
        <CustomSelect
          aria-label={t('discover.episodes')}
          value={bucketOf(search.minEpisodes, search.maxEpisodes)}
          onChange={(id) => onChange((p) => setEpisodes(p, id))}
          options={[
            { value: '', label: t('discover.anyEpisodes') },
            ...EPISODE_BUCKETS.map(({ id }) => ({ value: id, label: t(EPISODE_LABELS[id]) })),
          ]}
        />
      </Section>
      <Section title={t('discover.minimumScore')} badge={score && anilistOnly}>
        <CustomSelect
          aria-label={t('discover.minimumScore')}
          value={score}
          onChange={(v) => set('score', v)}
          options={[
            { value: '', label: t('discover.anyScore') },
            ...scores.map((n) => ({ value: String(n), label: t('discover.scoreAtLeast', { score: n }) })),
          ]}
        />
      </Section>
      <Section title={t('discover.studio')}>
        {/* Committed on Enter or when the box loses focus. */}
        <input
          type="text"
          aria-label={t('discover.studio')}
          placeholder={t('discover.studioPlaceholder')}
          value={studioText}
          onChange={(e) => setStudioText(e.target.value)}
          maxLength={80}
          autoComplete="off"
          spellCheck={false}
          onBlur={(e) => commitStudio(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && commitStudio(e.currentTarget.value)}
          className="h-9 w-full rounded-md bg-bg-input px-3 text-[13px] text-text-primary placeholder:text-text-muted"
        />
      </Section>
    </div>
  );
};
