import React from 'react';
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Minus, Plus } from 'lucide-react';
import { Button } from '../ui/Button';
import { SegmentedControl } from '../ui/SegmentedControl';
import { Slider } from './Slider';
import { formatTime } from './format';
import { usePlayerStore } from '../../stores/playerStore';
import { ASPECTS, isNeutral } from '../../lib/pictureAdjust';
import type { AspectChoice, PictureAdjust, PictureView } from '../../lib/pictureAdjust';
import type { Chapter } from '../../lib/timelineRanges';
import { t } from '../../i18n';
import type { TKey } from '../../i18n';

/** What the player hands the settings panel besides its own settings (see `usePlayerExtras`). */
export interface PlayerExtraControls {
  view: PictureView;
  zoomBy: (direction: 1 | -1) => void;
  moveBy: (dx: number, dy: number) => void;
  setAspect: (aspect: AspectChoice) => void;
  resetView: () => void;
  chapters: Chapter[];
  onSeekChapter: (time: number) => void;
}

const ASPECT_LABELS: Record<AspectChoice, string | TKey> = {
  original: 'playerPicture.aspectOriginal',
  '16_9': '16:9',
  '4_3': '4:3',
  '21_9': '21:9',
};

const AUDIO_STEPS_MS = [-100, -50, 50, 100] as const;

const note = (text: string) => <p className="text-xs text-text-muted">{text}</p>;

const seconds = (ms: number) => `${ms > 0 ? '+' : ''}${(ms / 1000).toFixed(2)}`;

/** Audio earlier or later, for the output device (embedded mpv only). */
export const AudioDelayControl: React.FC<{ engine: 'web' | 'mpv' }> = ({ engine }) => {
  const delay = usePlayerStore((s) => s.audioDelayMs);
  const setDelay = usePlayerStore((s) => s.setAudioDelayMs);
  const disabled = engine !== 'mpv';
  return (
    <div className="flex flex-col gap-2 rounded-md ui-inset bg-bg-surface px-3 py-3">
      <div className="flex items-center justify-between gap-3">
        <p className="text-[13px] font-medium text-text-primary">{t('playerPicture.audioDelay')}</p>
        <span className="text-xs tabular-nums text-text-secondary">{t('playerPicture.seconds', { value: seconds(delay) })}</span>
      </div>
      <div className="flex flex-wrap items-center gap-1.5">
        {AUDIO_STEPS_MS.map((step) => (
          <Button
            key={step}
            size="sm"
            variant="neutral"
            disabled={disabled}
            aria-label={t(step < 0 ? 'playerPicture.audioEarlier' : 'playerPicture.audioLater', { value: Math.abs(step) / 1000 })}
            onClick={() => setDelay(delay + step)}
          >
            {step > 0 ? '+' : '−'}
            {Math.abs(step) / 1000}
          </Button>
        ))}
        <Button size="sm" variant="ghost" disabled={disabled || delay === 0} onClick={() => setDelay(0)}>
          {t('playerPicture.reset')}
        </Button>
      </div>
      {note(t(disabled ? 'playerSettingsPanel.mpvOnly' : 'playerPicture.audioDelayHint'))}
    </div>
  );
};

const PAN_BUTTONS = [
  { Icon: ArrowLeft, dx: -1, dy: 0, label: 'playerPicture.panLeft' },
  { Icon: ArrowRight, dx: 1, dy: 0, label: 'playerPicture.panRight' },
  { Icon: ArrowUp, dx: 0, dy: -1, label: 'playerPicture.panUp' },
  { Icon: ArrowDown, dx: 0, dy: 1, label: 'playerPicture.panDown' },
] as const;

/** Zoom, move and aspect ratio of this episode. */
export const ViewControls: React.FC<{ extras: PlayerExtraControls }> = ({ extras }) => {
  const { view, zoomBy, moveBy, setAspect, resetView } = extras;
  const unchanged = view.zoom === 1 && view.panX === 0 && view.panY === 0 && view.aspect === 'original';
  return (
    <>
      <div className="flex flex-col gap-2 rounded-md ui-inset bg-bg-surface px-3 py-3">
        <div className="flex items-center justify-between gap-3">
          <p className="text-[13px] font-medium text-text-primary">{t('playerPicture.zoom')}</p>
          <span className="text-xs tabular-nums text-text-secondary">{Math.round(view.zoom * 100)}%</span>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <Button size="sm" variant="neutral" icon aria-label={t('playerPicture.zoomOut')} disabled={view.zoom <= 1} onClick={() => zoomBy(-1)}>
            <Minus aria-hidden="true" className="h-4 w-4" />
          </Button>
          <Button size="sm" variant="neutral" icon aria-label={t('playerPicture.zoomIn')} disabled={view.zoom >= 4} onClick={() => zoomBy(1)}>
            <Plus aria-hidden="true" className="h-4 w-4" />
          </Button>
          {PAN_BUTTONS.map(({ Icon, dx, dy, label }) => (
            <Button key={label} size="sm" variant="neutral" icon aria-label={t(label)} disabled={view.zoom <= 1} onClick={() => moveBy(dx, dy)}>
              <Icon aria-hidden="true" className="h-4 w-4" />
            </Button>
          ))}
        </div>
      </div>
      <p className="text-[13px] text-text-secondary">{t('playerPicture.aspect')}</p>
      <SegmentedControl<AspectChoice>
        size="sm"
        className="max-w-full flex-wrap"
        aria-label={t('playerPicture.aspect')}
        value={view.aspect}
        onChange={setAspect}
        options={ASPECTS.map((value) => ({ value, label: value === 'original' ? t('playerPicture.aspectOriginal') : (ASPECT_LABELS[value] as string) }))}
      />
      {note(t('playerPicture.viewHint'))}
      <div>
        <Button size="sm" variant="ghost" disabled={unchanged} onClick={resetView}>
          {t('playerPicture.resetView')}
        </Button>
      </div>
    </>
  );
};

const ADJUSTMENTS: { key: keyof PictureAdjust; label: TKey }[] = [
  { key: 'brightness', label: 'playerPicture.brightness' },
  { key: 'contrast', label: 'playerPicture.contrast' },
  { key: 'saturation', label: 'playerPicture.saturation' },
  { key: 'gamma', label: 'playerPicture.gamma' },
];

/** Brightness, contrast, saturation and gamma, kept for every episode. */
export const PictureControls: React.FC<{ engine: 'web' | 'mpv' }> = ({ engine }) => {
  const adjust = usePlayerStore((s) => s.pictureAdjust);
  const setAdjust = usePlayerStore((s) => s.setPictureAdjust);
  return (
    <>
      {ADJUSTMENTS.map(({ key, label }) => {
        // CSS has no gamma filter, so the web player leaves it out.
        const off = key === 'gamma' && engine !== 'mpv';
        return (
          <section key={key} className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between">
              <p className="text-[13px] text-text-secondary">{t(label)}</p>
              <span className="text-xs tabular-nums text-text-secondary">{adjust[key]}</span>
            </div>
            <Slider
              label={t(label)}
              value={adjust[key]}
              min={-100}
              max={100}
              step={1}
              keyStep={5}
              disabled={off}
              valueText={String(adjust[key])}
              onChange={(value) => setAdjust({ ...adjust, [key]: value })}
            />
            {off && note(t('playerSettingsPanel.mpvOnly'))}
          </section>
        );
      })}
      <div>
        <Button size="sm" variant="ghost" disabled={isNeutral(adjust)} onClick={() => setAdjust({ brightness: 0, contrast: 0, saturation: 0, gamma: 0 })}>
          {t('playerPicture.resetPicture')}
        </Button>
      </div>
    </>
  );
};

/** The chapters of a local file; each one jumps there. */
export const ChapterList: React.FC<{ chapters: Chapter[]; onSeek: (time: number) => void }> = ({ chapters, onSeek }) => (
  <ul className="flex flex-col gap-1">
    {chapters.map((chapter, index) => (
      <li key={`${chapter.time}-${index}`}>
        <button
          type="button"
          onClick={() => onSeek(chapter.time)}
          className="flex h-9 w-full cursor-pointer items-center gap-3 rounded-md ui-inset bg-bg-surface px-3 text-left text-[13px] text-text-secondary transition-colors hover:bg-bg-input hover:text-text-primary"
        >
          <span className="w-14 flex-shrink-0 tabular-nums text-text-muted">{formatTime(chapter.time)}</span>
          <span className="min-w-0 truncate">{chapter.title || t('playerPicture.chapterNumber', { number: index + 1 })}</span>
        </button>
      </li>
    ))}
  </ul>
);
