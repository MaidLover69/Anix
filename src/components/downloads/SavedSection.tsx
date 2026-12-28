import React, { useEffect, useId, useRef, useState } from 'react';
import { ArrowDownWideNarrow, CheckCircle2, ChevronDown, ListChecks, Trash2 } from 'lucide-react';
import clsx from 'clsx';
import { Button, hasOpenModal } from '../ui';
import { CoverThumb } from '../library/CoverThumb';
import { episodeLabel, formatBytes } from '../library/format';
import { t } from '../../i18n';
import type { DownloadRecord } from '../../types';
import { groupBySeries } from './groups';

const CHECKBOX = 'h-4 w-4 flex-shrink-0 accent-accent-600';

/** The saved episodes, per series, with a Select mode to delete several at once. */
export const SavedSection: React.FC<{
  records: DownloadRecord[];
  /** One episode's row; `lead` goes before its poster. */
  row: (record: DownloadRecord, lead: React.ReactNode) => React.ReactNode;
  onDelete: (records: DownloadRecord[]) => void;
}> = ({ records, row, onDelete }) => {
  const headingId = useId();
  const [selecting, setSelecting] = useState(false);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const [collapsed, setCollapsed] = useState<ReadonlySet<number>>(new Set());
  const [largestFirst, setLargestFirst] = useState(false);
  const selected = records.filter((r) => picked.has(r.id));
  const total = formatBytes(records.reduce((sum, r) => sum + (r.file_size ?? 0), 0));

  // Select and Cancel replace each other; the focus follows, unless it is somewhere else already.
  const toolbar = useRef<HTMLDivElement>(null);
  const selectButton = useRef<HTMLButtonElement>(null);
  const wasSelecting = useRef(selecting);
  useEffect(() => {
    if (wasSelecting.current === selecting) return;
    wasSelecting.current = selecting;
    if (document.activeElement && document.activeElement !== document.body) return;
    (selecting ? toolbar.current : selectButton.current)?.focus();
  }, [selecting]);

  const leave = () => {
    setSelecting(false);
    setPicked(new Set());
  };
  const pick = (ids: string[], on: boolean) => {
    const next = new Set(picked);
    ids.forEach((id) => (on ? next.add(id) : next.delete(id)));
    setPicked(next);
  };

  useEffect(() => {
    if (!selecting) return;
    // Capture phase: taken before TV mode's Back and leaving full screen, which skip a handled key.
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || hasOpenModal()) return;
      e.preventDefault();
      leave();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [selecting]);

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2
          id={headingId}
          className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-wider text-text-muted [&>svg]:h-3.5 [&>svg]:w-3.5"
        >
          <CheckCircle2 aria-hidden="true" />
          <span>
            {t('downloads.saved')} <span className="tabular-nums">({records.length}{total ? ` · ${total}` : ''})</span>
          </span>
        </h2>
        {selecting ? (
          <div ref={toolbar} tabIndex={-1} role="toolbar" aria-label={t('downloads.selectionActions')} className="flex flex-wrap items-center gap-2">
            <span role="status" className="text-xs tabular-nums text-text-secondary">
              {t('downloads.selectedCount', { count: selected.length })}
            </span>
            <Button variant="ghost" size="sm" disabled={selected.length === records.length} onClick={() => pick(records.map((r) => r.id), true)}>
              {t('downloads.selectAll')}
            </Button>
            <Button variant="ghost" size="sm" disabled={selected.length === 0} onClick={() => setPicked(new Set())}>
              {t('downloads.clearSelection')}
            </Button>
            <Button variant="danger" size="sm" disabled={selected.length === 0} onClick={() => onDelete(selected)}>
              <Trash2 aria-hidden="true" className="h-3.5 w-3.5" />
              {t('common.delete')}
            </Button>
            <Button variant="secondary" size="sm" onClick={leave}>
              {t('common.cancel')}
            </Button>
          </div>
        ) : (
          <div className="flex items-center gap-2">
            <Button variant={largestFirst ? 'secondary' : 'ghost'} size="sm" aria-pressed={largestFirst} onClick={() => setLargestFirst(!largestFirst)}>
              <ArrowDownWideNarrow aria-hidden="true" className="h-3.5 w-3.5" />
              {t('downloads.largestFirst')}
            </Button>
            <Button ref={selectButton} variant="secondary" size="sm" onClick={() => setSelecting(true)}>
              <ListChecks aria-hidden="true" className="h-3.5 w-3.5" />
              {t('downloads.select')}
            </Button>
          </div>
        )}
      </div>

      {groupBySeries(records, largestFirst).map((group) => {
        const ids = group.episodes.map((r) => r.id);
        const whole = ids.every((id) => picked.has(id));
        const open = !collapsed.has(group.id);
        const size = formatBytes(group.bytes);
        return (
          <div key={group.id} className="flex flex-col gap-2">
            <div className="flex items-center gap-3">
              <button
                type="button"
                aria-expanded={open}
                onClick={() => {
                  const next = new Set(collapsed);
                  if (open) next.add(group.id);
                  else next.delete(group.id);
                  setCollapsed(next);
                }}
                className="flex min-w-0 flex-1 items-center gap-3 rounded-md p-1 text-start"
              >
                <ChevronDown
                  aria-hidden="true"
                  className={clsx('h-4 w-4 flex-shrink-0 text-text-muted', !open && '-rotate-90 rtl:rotate-90')}
                />
                <CoverThumb src={group.cover} className="h-12 w-9 flex-shrink-0 rounded" />
                <span className="flex min-w-0 flex-col">
                  <span className="truncate text-[13px] font-semibold text-text-primary">{group.title}</span>
                  <span className="text-xs text-text-muted">
                    {t('downloads.episodeCount', { count: ids.length })}
                    {size ? ` · ${size}` : ''}
                  </span>
                </span>
              </button>
              <Button
                variant="ghost"
                size="sm"
                aria-pressed={whole}
                aria-label={t('downloads.selectSeriesFor', { title: group.title })}
                onClick={() => {
                  setSelecting(true);
                  pick(ids, !whole);
                }}
              >
                {t('downloads.selectSeries')}
              </Button>
            </div>
            {open && (
              <ul className="flex flex-col gap-2 ps-4">
                {group.episodes.map((record) => (
                  <React.Fragment key={record.id}>
                    {row(
                      record,
                      selecting ? (
                        <input
                          type="checkbox"
                          className={CHECKBOX}
                          checked={picked.has(record.id)}
                          aria-label={t('downloads.selectFor', {
                            name: t('downloads.rowName', { title: group.title, episode: episodeLabel(record.episode_num) }),
                          })}
                          onChange={(e) => pick([record.id], e.target.checked)}
                        />
                      ) : null
                    )}
                  </React.Fragment>
                ))}
              </ul>
            )}
          </div>
        );
      })}
    </section>
  );
};
