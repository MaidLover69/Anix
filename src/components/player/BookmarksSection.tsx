import React, { useState } from 'react';
import { Trash2 } from 'lucide-react';
import { Button } from '../ui/Button';
import { PanelSection } from './PlayerSidePanel';
import { formatTime } from './format';
import { bookmarkSeconds, bookmarkTitle, MAX_LABEL } from '../../lib/bookmarks';
import type { Bookmark } from '../../lib/bookmarks';
import { t } from '../../i18n';

interface BookmarksSectionProps {
  bookmarks: Bookmark[];
  /** Adds a bookmark at the current time with this label (may be empty); `onAdded` runs once it is saved. */
  onAdd: (label: string, onAdded?: () => void) => void;
  onJump: (seconds: number) => void;
  onDelete: (id: number) => void;
}

/** "Bookmarks" of the Now playing panel: add one here, jump to one, delete one. */
export const BookmarksSection: React.FC<BookmarksSectionProps> = ({ bookmarks, onAdd, onJump, onDelete }) => {
  const [label, setLabel] = useState('');
  const add = () => {
    onAdd(label.trim(), () => setLabel(''));
  };
  return (
    <PanelSection title={t('playerTracks.bookmarks')}>
      <form
        className="flex items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          add();
        }}
      >
        <input
          type="text"
          value={label}
          maxLength={MAX_LABEL}
          onChange={(e) => setLabel(e.target.value)}
          aria-label={t('playerTracks.bookmarkLabelField')}
          placeholder={t('playerTracks.bookmarkLabelField')}
          className="ui-select h-8 min-w-0 flex-1 rounded-md bg-bg-input px-3 text-[13px] text-text-primary"
        />
        <Button type="submit" size="sm" variant="secondary">
          {t('playerTracks.bookmarkAdd')}
        </Button>
      </form>
      {bookmarks.length === 0 ? (
        <p className="text-xs text-text-muted">{t('playerTracks.bookmarkEmpty')}</p>
      ) : (
        <ul className="flex flex-col gap-1">
          {bookmarks.map((bookmark) => {
            const time = formatTime(bookmarkSeconds(bookmark));
            const title = bookmarkTitle(bookmark, time);
            return (
              <li key={bookmark.id} className="flex items-center gap-1">
                <button
                  type="button"
                  aria-label={t('playerTracks.bookmarkJump', { name: title })}
                  onClick={() => onJump(bookmarkSeconds(bookmark))}
                  className="ui-inset flex h-9 min-w-0 flex-1 cursor-pointer items-center justify-between gap-3 rounded-md bg-bg-surface px-3 text-start text-[13px] text-text-secondary transition-colors hover:bg-bg-input hover:text-text-primary"
                >
                  <span dir="auto" className="truncate">{title}</span>
                  {bookmark.label && <span className="flex-shrink-0 text-xs tabular-nums text-text-muted">{time}</span>}
                </button>
                <Button
                  icon
                  size="sm"
                  variant="ghost"
                  aria-label={t('playerTracks.bookmarkDelete', { name: title })}
                  title={t('playerTracks.bookmarkDelete', { name: title })}
                  onClick={() => onDelete(bookmark.id)}
                >
                  <Trash2 aria-hidden="true" className="h-3.5 w-3.5" />
                </Button>
              </li>
            );
          })}
        </ul>
      )}
    </PanelSection>
  );
};
