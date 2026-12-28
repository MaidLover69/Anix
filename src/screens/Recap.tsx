/**
 * The yearly recap (`/recap`): this year's choice (`components/recap/`), then a story that plays by
 * itself, one card at a time, and a summary that can be saved as a picture.
 */
import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import { invoke } from '@tauri-apps/api/core';
import { Pause, Play } from 'lucide-react';
import { canGuess, CARDS, mixedTop, pickLine, seedFor, type CardId, type Pill } from '../components/recap/lines';
import { PillChoice } from '../components/recap/PillChoice';
import { Art, StoryCard, TYPE_ICONS, type Card } from '../components/recap/StoryCard';
import { genreLabel } from '../components/discover/options';
import { ShimmerImage } from '../components/ShimmerImage';
import { Button, EmptyState, ErrorState, errorMessage, hasOpenModal, Spinner } from '../components/ui';
import { useAccountStatus } from '../hooks/useAccounts';
import { useAniListStats } from '../hooks/useAniListStats';
import { useRecap } from '../hooks/useRecap';
import { useTvMode } from '../hooks/useTvMode';
import { prefersLessMotion } from '../lib/motion';
import { buildRecap, countedSince, MIN_EPISODES, recapYear, VIEWER_TYPES, viewerType, type Recap as Numbers } from '../lib/recap';
import { drawRecapPicture } from '../lib/recapPicture';
import { savedImage } from '../lib/savedImages';
import { useUIStore } from '../stores/uiStore';
import { formatNumber, locale, t } from '../i18n';

const date = (at: number, withYear = false) =>
  new Date(at).toLocaleDateString(locale(), { day: 'numeric', month: 'long', ...(withYear ? { year: 'numeric' } : {}) });
const clock = (at: number) => new Date(at).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
const roundHours = (minutes: number) => {
  const hours = minutes / 60;
  return hours < 10 ? Math.round(hours * 10) / 10 : Math.round(hours);
};

function cardsOf(r: Numbers): Card[] {
  const hours = roundHours(r.minutes);
  const first = r.top[0];
  const guess = canGuess(r);
  const type = viewerType(r);
  const most = Math.max(...r.months);
  const cards: (Card | false)[] = [
    { id: 'episodes', value: r.episodes, big: r.episodes, label: t('recap.unit.episodes', { count: r.episodes }) },
    { id: 'hours', value: hours, big: hours, label: t('recap.unit.hours', { count: hours }) },
    r.months.filter((n) => n > 0).length > 1 && {
      id: 'month',
      value: most,
      big: new Date(2026, r.months.indexOf(most), 1).toLocaleDateString(locale(), { month: 'long' }),
      label: t('recap.unit.month'),
      detail: t('common.episodeCount', { count: most }),
    },
    {
      id: 'series',
      value: r.series,
      big: r.series,
      label: t('recap.unit.series', { count: r.series }),
      detail: !guess && first?.title ? t('recap.mostWatched', { title: first.title, count: first.count }) : undefined,
    },
    r.finished !== null && { id: 'finished', value: r.finished, big: r.finished, label: t('recap.unit.finished', { count: r.finished }) },
    guess && { id: 'guess', value: 0 },
    r.genres.length > 0 && { id: 'genre', value: 0, big: genreLabel(r.genres[0]), label: t('recap.unit.genre') },
    { id: 'streak', value: r.longestStreak, big: r.longestStreak, label: t('recap.unit.streak', { count: r.longestStreak }) },
    r.busiest !== null && {
      id: 'busiest',
      value: r.busiest.count,
      big: r.busiest.count,
      label: t('recap.unit.busiest', { count: r.busiest.count, date: date(r.busiest.at) }),
    },
    r.latest !== null && {
      id: 'night',
      value: r.latest.nightMinutes,
      big: clock(r.latest.at),
      label: t('recap.unit.night', { date: date(r.latest.at) }),
    },
    { id: 'type', value: VIEWER_TYPES.indexOf(type), big: t(`recap.type.${type}`), label: t('recap.unit.type') },
  ];
  return cards.filter((c): c is Card => c !== false);
}

/** The top series' cover as a data address the canvas may draw; null when it cannot be had. */
async function coverData(url: string | null): Promise<string | null> {
  if (!url) return null;
  await invoke('save_image', { url }).catch(() => undefined);
  return savedImage(url);
}

// How long the first card waits for AniList's genres and finished series.
const ANILIST_WAIT_MS = 6000;

export const Recap: React.FC = () => {
  const year = recapYear(new Date());
  const navigate = useNavigate();
  const events = useRecap(year);
  const accounts = useAccountStatus();
  const connected = accounts.data?.anilist.connected ?? false;
  // Without AniList (or when it fails) the recap just has no genre and finished cards.
  const stats = useAniListStats(connected);
  const tv = useTvMode();
  const showToast = useUIStore((s) => s.showToast);
  const [pill, setPill] = useState<Pill | null>(null);
  const [lastPill, setLastPill] = useState<Pill | null>(null);
  const [index, setIndex] = useState(0);
  const [saving, setSaving] = useState(false);
  const [waitedEnough, setWaitedEnough] = useState(false);
  const [playing, setPlaying] = useState(true);
  const [picked, setPicked] = useState<number | null>(null);
  const primary = useRef<HTMLButtonElement>(null);
  const summary = useRef<HTMLDivElement>(null);

  // AniList only adds two cards: the pills never wait for it, the first card a few seconds. Later
  // answers are left out, so no card slips in between the ones on screen.
  const waiting = pill !== null && stats.isLoading && !waitedEnough;
  useEffect(() => {
    if (!waiting) return;
    const timer = window.setTimeout(() => setWaitedEnough(true), ANILIST_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [waiting]);
  const list = connected && !waitedEnough ? stats.data?.entries : undefined;
  const recap = useMemo(() => buildRecap(events.data?.events ?? [], year, list), [events.data, year, list]);
  const cards = cardsOf(recap);
  const count = cards.length;

  // Only when nothing has the focus (the story starts, or the button in use left with its card): a
  // card that turns by itself must not take it.
  useEffect(() => {
    if (pill && !waiting && document.activeElement === document.body) primary.current?.focus();
  }, [pill, waiting, index]);

  useEffect(() => {
    if (!pill) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || hasOpenModal()) return;
      if (e.key === 'Escape') {
        setPill(null);
      } else if (!tv.on && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
        // In TV mode the arrows move the focus between the buttons instead.
        const forward = (e.key === 'ArrowRight') !== (document.documentElement.dir === 'rtl');
        setIndex((i) => Math.max(0, Math.min(count, i + (forward ? 1 : -1))));
      } else return;
      e.preventDefault();
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [pill, count, tv.on]);

  if (events.isLoading || accounts.isLoading) {
    return (
      <div className="flex justify-center py-20">
        <Spinner size="lg" label={t('common.loading')} className="text-text-muted" />
      </div>
    );
  }
  if (events.isError) {
    return <ErrorState title={t('recap.loadError')} error={events.error} onRetry={() => events.refetch()} />;
  }
  if (recap.episodes < MIN_EPISODES) {
    return (
      <EmptyState
        title={t('recap.notEnough')}
        description={t('recap.notEnoughHint', { count: MIN_EPISODES, year })}
        action={
          <Button variant="secondary" onClick={() => navigate('/')}>
            {t('router.goHome')}
          </Button>
        }
      />
    );
  }

  const first = events.data?.first_watched_at ?? null;
  const since = countedSince(first, year);
  const note = since === null ? null : t('recap.since', { date: date(since) });
  const seed = seedFor(first, year);
  const at = Math.min(index, count);
  const card = at < count ? cards[at] : null;
  const line = (id: CardId, value: number) => (pill ? t(pickLine(pill, id, value, seed)) : '');
  const type = viewerType(recap);
  const TypeIcon = TYPE_ICONS[type];
  const mixed = mixedTop(recap, seed);
  const answer = recap.top[0].id;
  const guessing = card?.id === 'guess' && picked === null;
  // Without movement nothing turns by itself, so there is nothing to pause.
  const moving = !prefersLessMotion();
  // The closing line has no number of its own.
  const closing = line(CARDS[CARDS.length - 1], 0);

  const summaryStats: [string, string][] = [
    [formatNumber(recap.episodes), t('recap.unit.episodes', { count: recap.episodes })],
    [formatNumber(roundHours(recap.minutes)), t('recap.unit.hours', { count: roundHours(recap.minutes) })],
    [formatNumber(recap.series), t('recap.unit.series', { count: recap.series })],
    [t('recap.days', { count: recap.longestStreak }), t('recap.streakName')],
    ...(recap.busiest ? [[date(recap.busiest.at), t('recap.busiestName')] as [string, string]] : []),
    ...(recap.latest ? [[clock(recap.latest.at), t('recap.nightName')] as [string, string]] : []),
  ];
  const extras = [
    recap.genres.length > 0 ? t('recap.topGenres', { genres: recap.genres.map(genreLabel).join(', ') }) : null,
    recap.subShare !== null ? t('recap.subDub', { sub: recap.subShare, dub: 100 - recap.subShare }) : null,
    note,
  ].filter((x): x is string => x !== null);

  const save = async () => {
    const element = summary.current;
    if (!element) return;
    setSaving(true);
    try {
      const style = getComputedStyle(element);
      const color = (selector: string) => getComputedStyle(element.querySelector(selector) ?? element).color;
      // Read before the covers load: the card may be gone by then.
      const colors = {
        background: getComputedStyle(document.querySelector('.ui-app') ?? document.body).backgroundColor,
        card: style.backgroundColor,
        text: color('.text-text-primary'),
        muted: color('.text-text-muted'),
        pill: style.borderTopColor,
      };
      const font = getComputedStyle(document.body).fontFamily;
      const covers = await Promise.all(recap.top.map((s) => coverData(s.cover)));
      const pngBase64 = await drawRecapPicture({
        title: `Anix ${year} · ${t(`recap.type.${type}`)}`,
        stats: summaryStats,
        topHeading: t('recap.topSeries'),
        top: recap.top.map((s, i) => ({
          title: s.title,
          count: t('common.episodeCount', { count: s.count }),
          cover: covers[i],
        })),
        lines: [...extras, closing],
        rtl: document.documentElement.dir === 'rtl',
        colors,
        font,
      });
      if (await invoke<boolean>('save_recap_picture', { pngBase64, year })) {
        showToast({ type: 'success', title: t('recap.saved') });
      }
    } catch (err) {
      showToast({ type: 'error', title: t('recap.saveError'), message: errorMessage(err) });
    } finally {
      setSaving(false);
    }
  };

  const start = (chosen: Pill) => {
    setPill(chosen);
    setLastPill(chosen);
    setIndex(0);
    setPlaying(true);
    setWaitedEnough(false);
  };

  return (
    <div className="mx-auto flex max-w-2xl flex-col gap-5 pb-8">
      <div className="text-center">
        <h1 className="text-2xl font-bold text-text-primary">{t('recap.heading', { year })}</h1>
        {pill && note && <p className="mt-1 text-xs text-text-muted">{note}</p>}
      </div>

      {!pill ? (
        <PillChoice
          last={lastPill}
          onChoose={(chosen) => {
            setPicked(null);
            start(chosen);
          }}
        />
      ) : waiting ? (
        <div className="flex justify-center py-20">
          <Spinner size="lg" label={t('common.loading')} className="text-text-muted" />
        </div>
      ) : (
        <div role="group" aria-label={t('recap.cardsLabel')} data-pill={pill} data-moving={moving} className="flex flex-col gap-4">
          <div aria-hidden="true" className="flex gap-1.5">
            {Array.from({ length: count + 1 }, (_, i) => {
              const running = i === at && card !== null && moving;
              return (
                <span key={i} className="recap-part">
                  <i
                    key={`${i === at}`}
                    data-state={running ? (guessing ? 'empty' : 'running') : i <= at ? 'full' : 'empty'}
                    style={running ? { animationPlayState: playing ? 'running' : 'paused' } : undefined}
                    onAnimationEnd={() => setIndex(at + 1)}
                  />
                </span>
              );
            })}
          </div>
          <div id="recap-card" aria-live="polite">
            {card ? (
              <StoryCard
                key={card.id}
                card={card}
                pill={pill}
                line={line(card.id, card.id === 'guess' ? Number(picked === answer) : card.value)}
                cover={mixed[at % mixed.length].cover}
                months={recap.months}
                type={type}
                shows={mixed}
                answer={answer}
                picked={picked}
                onPick={setPicked}
              />
            ) : (
              <div ref={summary} className="recap-card flex flex-col gap-4 rounded-2xl ui-card bg-bg-card p-6 animate-fade-in">
                <div className="flex items-center justify-between gap-4">
                  <h2 className="flex items-center gap-2 text-2xl font-bold text-text-primary">
                    <TypeIcon aria-hidden="true" className="h-6 w-6" />
                    {t(`recap.type.${type}`)}
                  </h2>
                  {pill === 'red' && <Art card="summary" />}
                </div>
                <dl className="grid grid-cols-3 gap-3">
                  {summaryStats.map(([value, label]) => (
                    <div key={label} className="flex min-w-0 flex-col-reverse">
                      <dt className="text-xs text-text-muted">{label}</dt>
                      <dd className="text-xl font-semibold tabular-nums text-text-primary">{value}</dd>
                    </div>
                  ))}
                </dl>
                <h3 className="text-sm font-semibold text-text-primary">{t('recap.topSeries')}</h3>
                <ol className="flex flex-col gap-1.5">
                  {recap.top.map((show) => (
                    <li key={show.id} className="flex items-center gap-2 text-xs">
                      <ShimmerImage src={show.cover} alt="" className="aspect-[2/3] w-6 flex-shrink-0 rounded-sm" />
                      <span className="min-w-0 flex-1 truncate text-text-secondary">{show.title}</span>
                      <span className="tabular-nums text-text-muted">{t('common.episodeCount', { count: show.count })}</span>
                    </li>
                  ))}
                </ol>
                {extras.filter((x) => x !== note).map((x) => (
                  <p key={x} className="text-xs text-text-secondary">{x}</p>
                ))}
                <p className="text-sm text-text-primary">{closing}</p>
              </div>
            )}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3">
            <Button variant="neutral" onClick={() => (at === 0 ? setPill(null) : setIndex(at - 1))}>
              {t('recap.back')}
            </Button>
            {!card ? (
              <Button key="other" variant="ghost" onClick={() => start(pill === 'red' ? 'blue' : 'red')}>
                {t('recap.otherPill')}
              </Button>
            ) : (
              moving && (
                <Button
                  key="pause"
                  icon
                  variant="ghost"
                  aria-label={t(playing ? 'common.pause' : 'common.play')}
                  title={t(playing ? 'common.pause' : 'common.play')}
                  onClick={() => setPlaying(!playing)}
                >
                  {playing ? <Pause aria-hidden="true" className="h-4 w-4" /> : <Play aria-hidden="true" className="h-4 w-4" />}
                </Button>
              )
            )}
            <span className="text-xs tabular-nums text-text-muted">{t('recap.progress', { number: at + 1, total: count + 1 })}</span>
            {card ? (
              <Button ref={primary} aria-describedby="recap-card" variant="primary" onClick={() => setIndex(at + 1)}>
                {t('recap.next')}
              </Button>
            ) : (
              <Button ref={primary} aria-describedby="recap-card" variant="primary" disabled={saving} onClick={() => void save()}>
                {t('recap.savePicture')}
              </Button>
            )}
          </div>
        </div>
      )}
    </div>
  );
};
