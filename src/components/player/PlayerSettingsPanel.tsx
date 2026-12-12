import React, { useEffect, useId, useState } from 'react';
import type { RefObject } from 'react';
import { SegmentedControl } from '../ui/SegmentedControl';
import { Switch } from '../ui/Switch';
import { PanelSection, PlayerSidePanel } from './PlayerSidePanel';
import { AudioDelayControl, ChapterList, PictureControls, ViewControls } from './PlayerExtraSettings';
import type { PlayerExtraControls } from './PlayerExtraSettings';
import { SOUND_MODES } from '../../lib/soundMode';
import type { SoundMode } from '../../lib/soundMode';
import type { ScreenFit } from './playerLogic';
import { CUSTOM_SPEED_MAX, CUSTOM_SPEED_MIN, CUSTOM_SPEED_STEP, FIXED_SPEEDS, isFixedSpeed, parseCustomSpeed, speedSpot } from '../../lib/speed';
import { useSettings } from '../../hooks/useSettings';
import { ANIME4K_MODES, anime4kParts, anime4kPreset } from '../../lib/anime4k';
import type { Anime4kPreset, Anime4kQuality } from '../../lib/anime4k';
import { usePlayerStore } from '../../stores/playerStore';
import { UP_NEXT_SECONDS_OPTIONS } from '../../lib/upNext';
import { STILL_WATCHING_OPTIONS } from '../../lib/stillWatching';
import { SLEEP_MINUTES, startSleepMinutes } from '../../lib/sleepTimer';
import {
  FALLBACK_MAX_SECONDS,
  FALLBACK_MIN_SECONDS,
  FALLBACK_STEP_SECONDS,
  fallbackSecondsFor,
  resolveSkipModes,
  SKIP_KINDS,
} from '../../lib/skipMode';
import type { SkipKind, SkipMode } from '../../lib/skipMode';
import { onlyQuality } from '../../lib/tracks';
import { fetchMpvStats } from '../../hooks/useEmbeddedMpv';
import { t, type TKey } from '../../i18n';
import { Meme, type MemeSpot } from '../meme/Meme';

/** One choice of a list such as the stream's qualities. */
export interface PlayerMenuOption {
  value: string;
  label: string;
}

const CUSTOM = 'custom';

const PART_LABEL: Record<SkipKind, TKey> = {
  intro: 'playerEnd.partIntro',
  outro: 'playerEnd.partEnding',
  recap: 'playerEnd.partRecap',
};

/** A label with its meme, when the spot is given. */
const labelled = (plain: string, spot?: MemeSpot) => (spot ? <Meme spot={spot} plain={plain} /> : plain);

const FITS: { value: ScreenFit; labelKey: TKey }[] = [
  { value: 'fit', labelKey: 'playerSettingsPanel.fit' },
  { value: 'crop', labelKey: 'playerSettingsPanel.crop' },
  { value: 'fill', labelKey: 'playerSettingsPanel.fill' },
];

const SOUND_LABELS: Record<SoundMode, TKey> = {
  normal: 'playerPicture.soundNormal',
  dialogue: 'playerPicture.soundDialogue',
  night: 'playerPicture.soundNight',
};

const FIT_HINTS: Record<ScreenFit, TKey> = {
  fit: 'playerSettingsPanel.fitHint',
  crop: 'playerSettingsPanel.cropHint',
  fill: 'playerSettingsPanel.fillHint',
};

const Row: React.FC<{ label: React.ReactNode; hint?: string; children: (labelId: string) => React.ReactNode }> = ({
  label,
  hint,
  children,
}) => {
  const id = useId();
  return (
    <div className="flex items-center justify-between gap-4 rounded-md ui-inset bg-bg-surface px-3 py-3">
      <div className="min-w-0">
        <p id={id} className="text-[13px] font-medium text-text-primary">
          {label}
        </p>
        {hint && <p className="text-xs text-text-muted">{hint}</p>}
      </div>
      {children(id)}
    </div>
  );
};

interface PlayerSettingsPanelProps {
  isOpen: boolean;
  onClose: () => void;
  container?: HTMLElement | null;
  engine: 'web' | 'mpv';
  /** The anime on screen: the jump length without skip times is kept per anime. */
  anilistId: number;
  /** A watch party guest: the host decides when playback stops. */
  sleepLocked: boolean;
  rate: number;
  onRateChange: (rate: number) => void;
  /** Empty unless the stream offers a choice. */
  qualityOptions: PlayerMenuOption[];
  quality: string;
  /** The web player's `<video>`: its height names the one quality of a stream without a choice. */
  videoRef?: RefObject<HTMLVideoElement>;
  onQualityChange: (value: string) => void;
  soundMode: SoundMode;
  onSoundModeChange: (mode: SoundMode) => void;
  /** Zoom, picture and chapters (see `usePlayerExtras`). */
  extras: PlayerExtraControls;
  /** Play this episode again when it ends (for this episode only). */
  loopEpisode: boolean;
  onLoopEpisodeChange: () => void;
  /** More sections of the panel (bookmarks). */
  extraSections?: React.ReactNode;
}

/** "Settings" of the Now playing panel: speed, quality, screen, sound, upscaling, skipping. */
export const PlayerSettingsPanel: React.FC<PlayerSettingsPanelProps> = ({
  isOpen,
  onClose,
  container,
  engine,
  anilistId,
  sleepLocked,
  rate,
  onRateChange,
  qualityOptions,
  quality,
  onQualityChange,
  videoRef,
  soundMode,
  onSoundModeChange,
  extras,
  loopEpisode,
  onLoopEpisodeChange,
  extraSections,
}) => {
  const screenFit = usePlayerStore((s) => s.screenFit);
  const setScreenFit = usePlayerStore((s) => s.setScreenFit);
  const anime4k = usePlayerStore((s) => s.anime4k);
  const setAnime4k = usePlayerStore((s) => s.setAnime4k);
  const autoPlayNext = usePlayerStore((s) => s.autoPlayNext);
  const setAutoPlayNext = usePlayerStore((s) => s.setAutoPlayNext);
  const deband = usePlayerStore((s) => s.deband);
  const setDeband = usePlayerStore((s) => s.setDeband);
  const progressLine = usePlayerStore((s) => s.progressLine);
  const setProgressLine = usePlayerStore((s) => s.setProgressLine);
  const upNextCard = usePlayerStore((s) => s.upNextCard);
  const setUpNextCard = usePlayerStore((s) => s.setUpNextCard);
  const upNextSeconds = usePlayerStore((s) => s.upNextSeconds);
  const setUpNextSeconds = usePlayerStore((s) => s.setUpNextSeconds);
  const stillWatchingAfter = usePlayerStore((s) => s.stillWatchingAfter);
  const setStillWatchingAfter = usePlayerStore((s) => s.setStillWatchingAfter);
  const sleepTimer = usePlayerStore((s) => s.sleepTimer);
  const setSleepTimer = usePlayerStore((s) => s.setSleepTimer);
  const storedModes = usePlayerStore((s) => s.skipModes);
  const setSkipMode = usePlayerStore((s) => s.setSkipMode);
  const fallbackMap = usePlayerStore((s) => s.fallbackSeconds);
  const setFallbackSeconds = usePlayerStore((s) => s.setFallbackSeconds);
  // The same settings the Settings screen edits; there is no second copy in the player.
  const { data: settings } = useSettings();
  const modes = resolveSkipModes(storedModes, { intro: settings?.skip_intro ?? false, outro: settings?.skip_outro ?? false });
  const [typedFallback, setTypedFallback] = useState<string | null>(null);
  const upscale = anime4kParts(anime4k);
  // "Custom" stays selected while its field is open, and whenever the rate is not a fixed step.
  const [customOpen, setCustomOpen] = useState(false);
  const [typed, setTyped] = useState<string | null>(null);
  const custom = customOpen || !isFixedSpeed(rate);
  const speed = custom ? CUSTOM : String(rate);
  const typedSpeed = typed === null ? null : parseCustomSpeed(typed);
  // A stream without a choice of quality: the height it plays at, read when the panel opens.
  const single = isOpen && qualityOptions.length === 0;
  const [onlyHeight, setOnlyHeight] = useState<number | null>(null);
  useEffect(() => {
    if (!single) return;
    let alive = true;
    if (engine === 'mpv') {
      fetchMpvStats()
        .then((stats) => alive && setOnlyHeight(stats.height))
        .catch(() => alive && setOnlyHeight(null));
    } else setOnlyHeight(videoRef?.current?.videoHeight ?? null);
    return () => {
      alive = false;
    };
  }, [single, engine, videoRef]);

  return (
    <PlayerSidePanel isOpen={isOpen} onClose={onClose} title={<Meme spot="setBtn" plain={t('common.settings')} />} subtitle={t('playerSettingsPanel.subtitle')} container={container}>
      <PanelSection title={t('playerSettingsPanel.playback')}>
        <div className="flex flex-col gap-2">
          <p className="text-[13px] text-text-secondary">
            {t('playerSettingsPanel.speed')}{' '}
            <span className="tabular-nums text-text-muted">
              <Meme spot="spdKeys" plain={t('playerSettingsPanel.speedHint', { rate: Number(rate.toFixed(2)) })} />
            </span>
          </p>
          <SegmentedControl
            size="sm"
            className="max-w-full flex-wrap"
            aria-label={t('playerSettingsPanel.playbackSpeed')}
            value={speed}
            onChange={(value) => {
              setTyped(null);
              setCustomOpen(value === CUSTOM);
              if (value !== CUSTOM) onRateChange(Number(value));
            }}
            options={[
              ...FIXED_SPEEDS.map((rate) => ({
                value: String(rate),
                label: labelled(rate === 1 ? '1×' : `${rate}`, speedSpot(rate) ?? undefined),
              })),
              { value: CUSTOM, label: labelled(t('playerSettingsPanel.customSpeed'), 'spdCustom') },
            ]}
          />
          {custom && (
            <input
              type="number"
              inputMode="decimal"
              min={CUSTOM_SPEED_MIN}
              max={CUSTOM_SPEED_MAX}
              step={CUSTOM_SPEED_STEP}
              aria-label={t('playerSettingsPanel.customSpeed')}
              aria-invalid={typed !== null && typedSpeed === null}
              value={typed ?? Number(rate.toFixed(2))}
              onChange={(e) => setTyped(e.target.value)}
              // Applied on Enter or leaving the field, so typing 2.35 never plays 2× on the way.
              onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
              onBlur={() => {
                const next = typed === null ? null : parseCustomSpeed(typed);
                if (next !== null) onRateChange(next);
                setTyped(null);
              }}
              className="ui-select h-9 w-28 rounded-md bg-bg-input px-3 text-[13px] tabular-nums text-text-primary aria-[invalid=true]:ring-1 aria-[invalid=true]:ring-red-400"
            />
          )}
        </div>
        {qualityOptions.length === 0 && (
          <div className="flex flex-col gap-1">
            <p className="text-[13px] text-text-secondary">{t('playerSettingsPanel.quality')}</p>
            <p className="flex h-9 w-full items-center rounded-md bg-accent-tint px-3 text-[13px] text-accent-300">
              {t('playerSettingsPanel.onlyQuality', { quality: onlyQuality(onlyHeight) ?? t('common.auto') })}
            </p>
          </div>
        )}
        {qualityOptions.length > 0 && (
          <div className="flex flex-col gap-1" role="radiogroup" aria-label={t('playerSettingsPanel.quality')}>
            <p className="text-[13px] text-text-secondary">{t('playerSettingsPanel.quality')}</p>
            {qualityOptions.map((option) => (
              <button
                key={option.value}
                type="button"
                role="radio"
                aria-checked={option.value === quality}
                onClick={() => onQualityChange(option.value)}
                className={`flex h-9 w-full items-center rounded-md px-3 text-left text-[13px] cursor-pointer transition-colors ${
                  option.value === quality
                    ? 'bg-accent-tint text-accent-300'
                    : 'ui-inset bg-bg-surface text-text-secondary hover:bg-bg-input hover:text-text-primary'
                }`}
              >
                {labelled(
                  option.label,
                  option.value === '-1' ? 'qAuto' : option.label.startsWith('1080p') ? 'q1080' : undefined
                )}
              </button>
            ))}
          </div>
        )}
        <Row label={<Meme spot="autoplay" plain={t('playerSettingsPanel.autoPlayNext')} />} hint={t('playerSettingsPanel.autoPlayNextHint')}>
          {(id) => <Switch aria-labelledby={id} checked={autoPlayNext} onChange={setAutoPlayNext} />}
        </Row>
        <Row label={t('playerInput.loopEpisode')} hint={t('playerInput.loopEpisodeHint')}>
          {(id) => <Switch aria-labelledby={id} checked={loopEpisode} onChange={onLoopEpisodeChange} />}
        </Row>
        <Row label={t('playerEnd.upNextCard')} hint={t('playerEnd.upNextCardHint')}>
          {(id) => <Switch aria-labelledby={id} checked={upNextCard} onChange={setUpNextCard} />}
        </Row>
        {upNextCard && (
          <div className="flex flex-col gap-2">
            <p className="text-[13px] text-text-secondary">{t('playerEnd.countdown')}</p>
            <SegmentedControl
              size="sm"
              aria-label={t('playerEnd.countdown')}
              value={String(upNextSeconds)}
              onChange={(value) => setUpNextSeconds(Number(value))}
              options={UP_NEXT_SECONDS_OPTIONS.map((n) => ({ value: String(n), label: t('playerEnd.seconds', { count: n }) }))}
            />
          </div>
        )}
        <div className="flex flex-col gap-2">
          <p className="text-[13px] text-text-secondary">{t('playerEnd.stillWatchingSetting')}</p>
          <SegmentedControl
            size="sm"
            aria-label={t('playerEnd.stillWatchingSetting')}
            value={String(stillWatchingAfter)}
            onChange={(value) => setStillWatchingAfter(Number(value))}
            options={STILL_WATCHING_OPTIONS.map((n) => ({
              value: String(n),
              label: n === 0 ? t('common.off') : String(n),
            }))}
          />
          <p className="text-xs text-text-muted">{t('playerEnd.stillWatchingHint')}</p>
        </div>
      </PanelSection>

      {extraSections}

      <PanelSection title={t('playerEnd.sleepTitle')}>
        <div role="group" aria-label={t('playerEnd.sleepTitle')} className="flex flex-wrap gap-1.5">
          {[
            { key: 'off', label: t('common.off'), pressed: sleepTimer === null, start: () => null },
            ...SLEEP_MINUTES.map((minutes) => ({
              key: `m${minutes}`,
              label: t('playerEnd.sleepMinutes', { count: minutes }),
              pressed: false,
              start: () => startSleepMinutes(minutes, Date.now()),
            })),
            { key: 'episode', label: t('playerEnd.sleepEpisode'), pressed: sleepTimer?.kind === 'episode', start: () => ({ kind: 'episode' as const }) },
          ].map((choice) => (
            <button
              key={choice.key}
              type="button"
              disabled={sleepLocked}
              aria-pressed={choice.pressed}
              onClick={() => setSleepTimer(choice.start())}
              className={`h-8 rounded-md px-3 text-[13px] tabular-nums cursor-pointer transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${
                choice.pressed ? 'bg-accent-tint text-accent-300' : 'ui-inset bg-bg-surface text-text-secondary hover:bg-bg-input hover:text-text-primary'
              }`}
            >
              {choice.label}
            </button>
          ))}
        </div>
        <p className="text-xs text-text-muted">{sleepLocked ? t('playerEnd.sleepGuest') : t('playerEnd.sleepHint')}</p>
      </PanelSection>

      <PanelSection title={t('playerSettingsPanel.screen')}>
        <SegmentedControl
          size="sm"
          aria-label={t('playerSettingsPanel.screenSize')}
          value={screenFit}
          onChange={setScreenFit}
          options={FITS.map(({ value, labelKey }) => ({ value, label: labelled(t(labelKey), value === 'fill' ? 'fill' : undefined) }))}
        />
        <p className="text-xs text-text-muted">{t(FIT_HINTS[screenFit])}</p>
        <Row label={t('playerInput.progressLine')} hint={t('playerInput.progressLineHint')}>
          {(id) => <Switch aria-labelledby={id} checked={progressLine} onChange={setProgressLine} />}
        </Row>
        <ViewControls extras={extras} />
      </PanelSection>

      <PanelSection title={t('playerPicture.picture')}>
        <PictureControls engine={engine} />
      </PanelSection>

      {extras.chapters.length > 0 && (
        <PanelSection title={t('playerPicture.chapters')}>
          <ChapterList chapters={extras.chapters} onSeek={extras.onSeekChapter} />
        </PanelSection>
      )}

      <PanelSection title={t('playerSettingsPanel.sound')}>
        <SegmentedControl<SoundMode>
          size="sm"
          aria-label={t('playerSettingsPanel.sound')}
          value={soundMode}
          onChange={onSoundModeChange}
          options={SOUND_MODES.map((mode) => ({
            value: mode,
            label: labelled(t(SOUND_LABELS[mode]), mode === 'dialogue' ? 'boost' : undefined),
            // The web player has one compressor (Dialogue); Night is mpv's own leveller.
            disabled: mode === 'night' && engine !== 'mpv',
          }))}
        />
        <p className="text-xs text-text-muted">
          {soundMode === 'dialogue' ? t('playerSettingsPanel.dialogueBoostHint') : soundMode === 'night' ? t('playerPicture.soundNightHint') : t('playerPicture.soundNormalHint')}
          {engine !== 'mpv' && ` ${t('playerPicture.soundNightWeb')}`}
        </p>
        <AudioDelayControl engine={engine} />
        <Row label={t('playerPicture.deband')} hint={t(engine === 'mpv' ? 'playerPicture.debandHint' : 'playerSettingsPanel.mpvOnly')}>
          {(id) => <Switch aria-labelledby={id} checked={deband} disabled={engine !== 'mpv'} onChange={setDeband} />}
        </Row>
      </PanelSection>

      <PanelSection title={<Meme spot="a4k" plain={t('playerSettingsPanel.upscaling')} />}>
        {engine === 'mpv' ? (
          <>
            <SegmentedControl
              size="sm"
              aria-label={t('playerSettingsPanel.anime4kMode')}
              value={upscale.mode}
              onChange={(mode) => setAnime4k(anime4kPreset(mode, upscale.quality))}
              options={ANIME4K_MODES.map(({ value, label }) => ({ value, label: value === 'off' ? t('common.off') : label }))}
            />
            <SegmentedControl<Anime4kQuality>
              size="sm"
              aria-label={t('playerSettingsPanel.anime4kQuality')}
              value={upscale.quality}
              onChange={(quality) => setAnime4k(anime4kPreset(upscale.mode === 'off' ? 'a' : upscale.mode, quality) as Anime4kPreset)}
              options={[
                { value: 'fast', label: t('playerSettingsPanel.fast') },
                { value: 'hq', label: t('playerSettingsPanel.hq') },
              ]}
            />
            <p className="text-xs text-text-muted">{t(ANIME4K_MODES.find((m) => m.value === upscale.mode)?.hintKey ?? 'anime4k.offHint')}</p>
          </>
        ) : (
          <p className="text-xs text-text-muted">{t('playerSettingsPanel.mpvOnly')}</p>
        )}
      </PanelSection>

      <PanelSection title={t('playerSettingsPanel.skipping')}>
        {SKIP_KINDS.map((kind) => (
          <div key={kind} className="flex flex-col gap-2">
            <p className="text-[13px] text-text-secondary">
              {kind === 'intro' ? (
                <Meme spot="skipIntro" plain={t('playerEnd.partIntro')} />
              ) : kind === 'outro' ? (
                <Meme spot="skipOutro" plain={t('playerEnd.partEnding')} />
              ) : (
                t('playerEnd.partRecap')
              )}
            </p>
            <SegmentedControl<SkipMode>
              size="sm"
              aria-label={t(PART_LABEL[kind])}
              value={modes[kind]}
              onChange={(mode) => setSkipMode(kind, mode)}
              options={[
                { value: 'off', label: t('common.off') },
                { value: 'button', label: t('playerEnd.modeButton') },
                { value: 'auto', label: t('playerEnd.modeAuto') },
              ]}
            />
          </div>
        ))}
        <p className="text-xs text-text-muted">{t('playerEnd.modesHint')}</p>
        <Row label={t('playerEnd.fallbackLength')} hint={t('playerEnd.fallbackLengthHint')}>
          {(id) => (
            <input
              type="number"
              inputMode="numeric"
              aria-labelledby={id}
              min={FALLBACK_MIN_SECONDS}
              max={FALLBACK_MAX_SECONDS}
              step={FALLBACK_STEP_SECONDS}
              value={typedFallback ?? fallbackSecondsFor(fallbackMap, anilistId)}
              onChange={(e) => setTypedFallback(e.target.value)}
              // Applied on Enter or leaving the field, so typing 100 never saves 1 on the way.
              onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
              onBlur={() => {
                // A cleared field keeps the length it showed (Number('') would save the minimum).
                if (typedFallback !== null && typedFallback.trim() !== '') setFallbackSeconds(anilistId, Number(typedFallback));
                setTypedFallback(null);
              }}
              className="ui-select h-9 w-20 rounded-md bg-bg-input px-3 text-[13px] tabular-nums text-text-primary"
            />
          )}
        </Row>
      </PanelSection>
    </PlayerSidePanel>
  );
};
