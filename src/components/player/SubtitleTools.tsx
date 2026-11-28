import React from 'react';
import { ChevronLeft, ChevronRight, FileUp } from 'lucide-react';
import { Button } from '../ui/Button';
import { Switch } from '../ui/Switch';
import { usePlayerStore } from '../../stores/playerStore';
import { t } from '../../i18n';

interface SubtitleToolsProps {
  /** Opens the file picker. */
  onPickFile: () => void;
  onPreviousLine: () => void;
  onNextLine: () => void;
  /** `this`: the line showing (or the last one) starts now; `next`: the next line does. */
  onSync: (which: 'this' | 'next') => void;
  onForget: () => void;
  /** Something is saved for this show. */
  hasSaved: boolean;
}

/** The subtitle panel's extras: a file from disk, line by line syncing, remembered choices, rewind. */
export const SubtitleTools: React.FC<SubtitleToolsProps> = ({ onPickFile, onPreviousLine, onNextLine, onSync, onForget, hasSaved }) => {
  const rewind = usePlayerStore((s) => s.rewindSubtitles);
  const setRewind = usePlayerStore((s) => s.setRewindSubtitles);
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-1">
        <Button size="sm" variant="neutral" onClick={onPickFile} className="self-start">
          <FileUp aria-hidden="true" className="h-4 w-4" />
          {t('playerTracks.pickFile')}
        </Button>
        <p className="text-xs text-text-muted">{t('playerTracks.pickFileHint')}</p>
      </div>

      <section aria-label={t('playerTracks.lines')} className="flex flex-col gap-2">
        <h4 className="text-[11px] font-semibold uppercase tracking-wider text-text-muted">{t('playerTracks.lines')}</h4>
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant="neutral" onClick={onPreviousLine}>
            <ChevronLeft aria-hidden="true" className="h-4 w-4 rtl:rotate-180" />
            {t('playerTracks.previousLine')}
          </Button>
          <Button size="sm" variant="neutral" onClick={onNextLine}>
            {t('playerTracks.nextLine')}
            <ChevronRight aria-hidden="true" className="h-4 w-4 rtl:rotate-180" />
          </Button>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant="neutral" onClick={() => onSync('this')}>
            {t('playerTracks.syncThis')}
          </Button>
          <Button size="sm" variant="neutral" onClick={() => onSync('next')}>
            {t('playerTracks.syncNext')}
          </Button>
        </div>
        <p className="text-xs text-text-muted">{t('playerTracks.linesHint')}</p>
      </section>

      <div className="flex items-center justify-between gap-4 rounded-md ui-inset bg-bg-surface px-3 py-3">
        <div className="min-w-0">
          <p id="rewind-subs-label" className="text-[13px] font-medium text-text-primary">{t('playerTracks.rewind')}</p>
          <p className="text-xs text-text-muted">{t('playerTracks.rewindHint')}</p>
        </div>
        <Switch aria-labelledby="rewind-subs-label" checked={rewind} onChange={setRewind} />
      </div>

      <div className="flex flex-col gap-1">
        <Button size="sm" variant="ghost" disabled={!hasSaved} onClick={onForget} className="self-start">
          {t('playerTracks.forget')}
        </Button>
        <p className="text-xs text-text-muted">{t('playerTracks.forgetHint')}</p>
      </div>
    </div>
  );
};
