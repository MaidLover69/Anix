import React, { useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { CycleChip, cycleState } from './CycleChip';
import { useSettings } from '../../hooks/useSettings';
import { t } from '../../i18n';

interface Tag {
  name: string;
  category: string;
}

// Shown only when the backend cannot list AniList's themes.
const COMMON_TAGS: Tag[] = [
  'Isekai', 'School', 'Magic', 'Shounen', 'Seinen', 'Shoujo', 'Josei', 'Iyashikei', 'Reincarnation', 'Time Manipulation',
  'Super Power', 'Military', 'Vampire', 'Samurai', 'Cyberpunk', 'Post-Apocalyptic', 'Coming of Age', 'Found Family',
  'Love Triangle', 'Tragedy',
].map((name) => ({ name, category: '' }));

interface TagPickerProps {
  wanted?: string[];
  leftOut?: string[];
  onCycle: (tag: string) => void;
}

/** AniList's themes by category, with a search field. */
export const TagPicker: React.FC<TagPickerProps> = ({ wanted, leftOut, onCycle }) => {
  const hideAdult = useSettings().data?.hide_adult_content !== false;
  const [text, setText] = useState('');
  const { data } = useQuery({
    queryKey: ['animeTags', hideAdult],
    queryFn: () => invoke<Tag[]>('anime_tags'),
    staleTime: 60 * 60 * 1000,
    retry: false,
  });
  const groups = useMemo(() => {
    const needle = text.trim().toLowerCase();
    const found = (data?.length ? data : COMMON_TAGS).filter((tag) => tag.name.toLowerCase().includes(needle));
    const byCategory = new Map<string, Tag[]>();
    for (const tag of found) byCategory.set(tag.category, [...(byCategory.get(tag.category) ?? []), tag]);
    return [...byCategory];
  }, [data, text]);

  return (
    <div className="flex flex-col gap-2">
      <input
        type="search"
        aria-label={t('discover.searchThemes')}
        placeholder={t('discover.searchThemes')}
        value={text}
        onChange={(e) => setText(e.target.value)}
        autoComplete="off"
        spellCheck={false}
        className="h-8 w-full rounded-md bg-bg-input px-3 text-[13px] text-text-primary placeholder:text-text-muted"
      />
      <div className="flex max-h-56 flex-col gap-2 overflow-y-auto p-0.5">
        {groups.length === 0 && <p className="text-xs text-text-muted">{t('discover.noThemes')}</p>}
        {groups.map(([category, tags]) => (
          <div key={category} role="group" aria-label={category || t('discover.themes')} className="flex flex-wrap gap-1.5">
            {category && <p className="w-full text-[11px] font-medium text-text-muted">{category}</p>}
            {tags.map((tag) => (
              <CycleChip key={tag.name} label={tag.name} state={cycleState(tag.name, wanted, leftOut)} onClick={() => onCycle(tag.name)} />
            ))}
          </div>
        ))}
      </div>
    </div>
  );
};
