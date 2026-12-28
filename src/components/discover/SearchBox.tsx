import React, { useEffect, useId, useState } from 'react';
import clsx from 'clsx';
import { Search, X } from 'lucide-react';
import { mediaFormatLabel } from '../library/format';
import { t } from '../../i18n';
import type { Media } from '../../types';

interface SearchBoxProps {
  value: string;
  placeholder: string;
  /** Titles found for exactly what is typed; empty while they load. */
  suggestions: Media[];
  onChange: (value: string) => void;
  /** Enter with no title highlighted: show the full results. */
  onSubmit: () => void;
  onPick: (anime: Media) => void;
}

const titleOf = (m: Media) => m.title.english || m.title.user_preferred || m.title.romaji || m.title.native || '';

/** The search field with its titles-as-you-type list. It only shows what the screen already read. */
export const SearchBox: React.FC<SearchBoxProps> = ({ value, placeholder, suggestions, onChange, onSubmit, onPick }) => {
  const listId = useId();
  const [focused, setFocused] = useState(false);
  const [dismissed, setDismissed] = useState(true);
  const [active, setActive] = useState(-1);
  const open = focused && !dismissed && value.trim().length >= 2 && suggestions.length > 0;
  const current = open ? suggestions[active] : undefined;
  useEffect(() => setActive(-1), [value]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    // Closed, the arrows are the field's, except that Down opens the list again (TV mode moves on instead).
    const reopen = e.key === 'ArrowDown' && !document.documentElement.hasAttribute('data-tv');
    if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && suggestions.length > 0 && (open || reopen)) {
      e.preventDefault();
      setDismissed(false);
      const step = e.key === 'ArrowDown' ? 1 : -1;
      // -1 is "nothing highlighted", so the arrows wrap through it.
      setActive((i) => ((i + 1 + step + suggestions.length + 1) % (suggestions.length + 1)) - 1);
    } else if (e.key === 'Escape' && open) {
      e.preventDefault();
      e.stopPropagation();
      setDismissed(true);
    } else if (e.key === 'Enter') {
      setDismissed(true);
      if (current) onPick(current);
      else if (value.trim()) onSubmit();
    }
  };

  return (
    <div className="relative min-w-[200px] flex-1">
      <Search aria-hidden="true" className="pointer-events-none absolute start-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted" />
      <input
        type="text"
        role="combobox"
        aria-label={t('discover.searchLabel')}
        aria-expanded={open}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={current ? `${listId}-${active}` : undefined}
        placeholder={placeholder}
        autoComplete="off"
        spellCheck={false}
        value={value}
        onChange={(e) => {
          setDismissed(false);
          onChange(e.target.value);
        }}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        onKeyDown={onKeyDown}
        className="h-9 w-full rounded-md bg-bg-input ps-9 pe-9 text-[13px] text-text-primary placeholder:text-text-muted"
      />
      {value && (
        <button
          type="button"
          aria-label={t('discover.clearSearch')}
          onClick={() => onChange('')}
          className="absolute end-1 top-1/2 flex h-7 w-7 -translate-y-1/2 cursor-pointer items-center justify-center rounded-md text-text-muted transition-colors hover:text-text-primary"
        >
          <X aria-hidden="true" className="h-4 w-4" />
        </button>
      )}
      <ul
        id={listId}
        role="listbox"
        aria-label={t('discover.suggestions')}
        hidden={!open}
        // Keeps the focus in the field while a title is clicked.
        onMouseDown={(e) => e.preventDefault()}
        className="ui-menu absolute inset-x-0 top-full z-30 mt-1 max-h-[24rem] overflow-y-auto rounded-xl border border-border-strong bg-bg-elevated p-1 shadow-pop"
      >
        {suggestions.map((anime, i) => (
          <li
            key={anime.id}
            id={`${listId}-${i}`}
            role="option"
            aria-selected={i === active}
            onMouseMove={() => setActive(i)}
            onClick={() => onPick(anime)}
            className={clsx('flex cursor-pointer items-center gap-3 rounded-lg p-1.5', i === active && 'bg-ink/10')}
          >
            <img src={anime.cover_image.large ?? undefined} alt="" className="h-14 w-10 flex-shrink-0 rounded-md bg-bg-input object-cover" />
            <span className="min-w-0">
              <bdi className="block truncate text-[13px] font-medium text-text-primary">{titleOf(anime)}</bdi>
              <span className="text-xs text-text-muted">
                {[anime.season_year, anime.format && mediaFormatLabel(anime.format)].filter(Boolean).join(' · ')}
              </span>
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
};
