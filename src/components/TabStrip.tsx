import React, { useEffect, useRef } from 'react';
import { Plus, X } from 'lucide-react';
import clsx from 'clsx';
import { useAnimeDetails } from '../hooks/useAniList';
import { parseAnimeId } from '../lib/routes';
import { tabKeyTarget } from '../lib/tabs';
import { t, type TKey } from '../i18n';
import { closeTab, openTab, switchTab, useTabsStore } from '../stores/tabsStore';

const SCREEN_NAMES: Record<string, TKey> = {
  '/': 'sidebar.home',
  '/discover': 'sidebar.discover',
  '/library': 'library.title',
  '/schedule': 'sidebar.schedule',
  '/settings': 'common.settings',
  '/notifications': 'notifications.title',
  '/downloads': 'downloads.title',
  '/recap': 'recap.title',
};

/** The anime of an `/detail/<id>` or `/watch/<id>/<n>` path, or null. */
const animeId = (path: string): number | null => parseAnimeId(/^\/(?:detail|watch)\/([^/?]+)/.exec(path)?.[1]);

/** The tab's name: its anime's title where known, else the screen's name. */
function useTabTitle(path: string): string {
  const id = animeId(path);
  const { data } = useAnimeDetails(id);
  const title = data?.title?.english || data?.title?.userPreferred || data?.title?.romaji;
  if (id !== null) return title || t('tabs.anime');
  return t(SCREEN_NAMES[path.split('?')[0]] ?? 'sidebar.home');
}

const CLOSE_HINT_ID = 'tab-close-hint';

const ICON_BUTTON =
  'flex h-6 w-6 flex-shrink-0 items-center justify-center rounded-sm text-text-muted cursor-pointer transition-colors hover:bg-ink/10 hover:text-text-primary focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent-500';

const Tab: React.FC<{ index: number; path: string; active: boolean; count: number; onKeyMove: (to: number) => void }> = ({
  index,
  path,
  active,
  count,
  onKeyMove,
}) => {
  const title = useTabTitle(path);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (active) ref.current?.scrollIntoView({ inline: 'nearest', block: 'nearest' });
  }, [active]);
  const onKeyDown = (e: React.KeyboardEvent) => {
    const to = tabKeyTarget(e.key, getComputedStyle(e.currentTarget).direction === 'rtl', index, count);
    if (e.key === 'Delete') {
      e.preventDefault();
      closeTab(index);
      return;
    }
    if (to < 0) return;
    e.preventDefault();
    onKeyMove(to);
  };
  return (
    <div
      ref={ref}
      role="presentation"
      className={clsx(
        'flex h-6 min-w-[5.5rem] max-w-[11rem] flex-1 items-center rounded-md transition-colors',
        active ? 'bg-accent-tint text-accent-300' : 'text-text-secondary hover:bg-ink/5 hover:text-text-primary'
      )}
    >
      <button
        type="button"
        role="tab"
        aria-selected={active}
        tabIndex={active ? 0 : -1}
        data-tab-index={index}
        onClick={() => switchTab(index)}
        onKeyDown={onKeyDown}
        // Middle-click closes, as in a browser; the key way is Delete (also Ctrl+W), told by the hint below.
        onMouseDown={(e) => e.button === 1 && e.preventDefault()}
        onAuxClick={(e) => {
          if (e.button === 1) closeTab(index);
        }}
        aria-describedby={CLOSE_HINT_ID}
        title={title}
        className="h-full min-w-0 flex-1 truncate rounded-md px-2 text-start text-xs font-medium cursor-pointer focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent-500"
      >
        <span dir="auto">{title}</span>
      </button>
      {/* Mouse-only: the tablist holds tabs alone, so this is out of the tab order and the accessibility tree. */}
      <button type="button" tabIndex={-1} aria-hidden="true" title={t('tabs.closeTab')} onClick={() => closeTab(index)} className={ICON_BUTTON}>
        <X aria-hidden="true" className="h-3 w-3" />
      </button>
    </div>
  );
};

/** The tabs in the title bar; the strip scrolls sideways when they do not fit. */
export const TabStrip: React.FC = () => {
  const { tabs, active } = useTabsStore((s) => s.state);
  const listRef = useRef<HTMLDivElement>(null);
  const move = (to: number) => {
    switchTab(to);
    requestAnimationFrame(() => listRef.current?.querySelector<HTMLElement>(`[data-tab-index="${to}"]`)?.focus());
  };
  return (
    <div data-tauri-drag-region className="mx-1 flex min-w-0 flex-1 items-center gap-1">
      {tabs.length > 1 && (
        <>
        <span id={CLOSE_HINT_ID} className="sr-only">
          {t('tabs.closeHint')}
        </span>
        <div
          ref={listRef}
          role="tablist"
          aria-label={t('tabs.list')}
          className="flex min-w-0 items-center gap-1 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        >
          {tabs.map((tab, i) => (
            <Tab key={tab.stack[0].id} index={i} path={tab.stack[tab.index].path} active={i === active} count={tabs.length} onKeyMove={move} />
          ))}
        </div>
        </>
      )}
      <button type="button" aria-label={t('tabs.new')} title={t('tabs.new')} onClick={() => openTab()} className={ICON_BUTTON}>
        <Plus aria-hidden="true" className="h-3.5 w-3.5" />
      </button>
    </div>
  );
};
