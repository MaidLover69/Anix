/** One card of the recap's story: a number that counts up, the year's months, the guess or the viewer type. */
import React, { useEffect, useState } from 'react';
import { CalendarHeart, Check, Compass, Flame, Heart, Moon, Sparkles, X, Zap, type LucideIcon } from 'lucide-react';
import { formatNumber, locale, t } from '../../i18n';
import { ANIMATED } from '../../lib/memeCatalogue';
import { prefersLessMotion } from '../../lib/motion';
import type { RecapSeries, ViewerType } from '../../lib/recap';
import { ShimmerImage } from '../ShimmerImage';
import { RED_ART, type CardId, type Pill } from './lines';

export interface Card {
  id: CardId;
  /** The number the line is chosen by. */
  value: number;
  /** A number counts up; text just shows. */
  big?: string | number;
  label?: string;
  detail?: string;
}

const COUNT_UP_MS = 900;

const CountUp: React.FC<{ to: number }> = ({ to }) => {
  const [shown, setShown] = useState(() => (prefersLessMotion() ? to : 0));
  useEffect(() => {
    if (prefersLessMotion()) return setShown(to);
    let frame = 0;
    const start = performance.now();
    const step = (now: number) => {
      const part = Math.min(1, (now - start) / COUNT_UP_MS);
      setShown(part < 1 ? Math.round(to * (1 - (1 - part) ** 3)) : to);
      if (part < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [to]);
  return (
    <>
      <span aria-hidden="true">{formatNumber(shown)}</span>
      <span className="sr-only">{formatNumber(to)}</span>
    </>
  );
};

export const Art: React.FC<{ card: CardId }> = ({ card }) => {
  const name = RED_ART[card];
  if (!name) return null;
  const still = ANIMATED.has(name) && prefersLessMotion() ? '.still' : '';
  return (
    <img
      src={`memes/${name}${still}.webp`}
      alt=""
      aria-hidden="true"
      draggable={false}
      className={`${card === 'summary' ? 'max-h-20' : 'max-h-40'} recap-pop max-w-full rounded-lg object-contain`}
      onError={(e) => (e.currentTarget.style.display = 'none')}
    />
  );
};

const Months: React.FC<{ months: number[] }> = ({ months }) => {
  const most = Math.max(...months);
  const top = months.indexOf(most);
  return (
    <div aria-hidden="true" className="flex h-32 w-full max-w-md items-end gap-2">
      {months.map((count, i) => (
        <div key={i} className="flex h-full flex-1 flex-col items-center justify-end gap-1">
          <span
            data-top={i === top}
            className="recap-month w-full rounded-t"
            style={{ height: `${count > 0 ? Math.max(4, (count / most) * 100) : 1}%`, animationDelay: `${i * 40}ms` }}
          />
          <span className="text-[11px] text-white/70">{new Date(2026, i, 1).toLocaleDateString(locale(), { month: 'narrow' })}</span>
        </div>
      ))}
    </div>
  );
};

const Guess: React.FC<{ shows: RecapSeries[]; answer: number; picked: number | null; onPick: (id: number) => void }> = ({ shows, answer, picked, onPick }) => (
  <>
    <h2 id="recap-guess" className="text-2xl font-bold">{t('recap.guess')}</h2>
    <div role="group" aria-labelledby="recap-guess" className="flex flex-wrap justify-center gap-4">
      {shows.map((show) => {
        const right = show.id === answer;
        const Mark = right ? Check : X;
        return (
          <button
            key={show.id}
            type="button"
            aria-disabled={picked !== null}
            onClick={() => picked === null && onPick(show.id)}
            className={`flex w-28 flex-col gap-1.5 rounded-lg p-1.5 text-center transition-opacity ${
              picked === null ? 'cursor-pointer hover:bg-white/15 focus-visible:bg-white/15' : right ? 'bg-white/20' : 'cursor-default opacity-60'
            }`}
          >
            <span className="relative block">
              <ShimmerImage src={show.cover} alt="" className="aspect-[2/3] w-full rounded-md" />
              {picked !== null && (right || show.id === picked) && (
                <span className="recap-pop absolute inset-0 flex items-center justify-center rounded-md bg-black/45">
                  <Mark aria-hidden="true" className="h-12 w-12" strokeWidth={3} />
                </span>
              )}
            </span>
            <span className="line-clamp-2 text-xs">{show.title}</span>
            {picked !== null && <span className="text-xs font-semibold tabular-nums">{t('common.episodeCount', { count: show.count })}</span>}
          </button>
        );
      })}
    </div>
  </>
);

export const TYPE_ICONS: Record<ViewerType, LucideIcon> = {
  owl: Moon,
  binger: Zap,
  weekend: CalendarHeart,
  loyal: Heart,
  explorer: Compass,
  steady: Flame,
  free: Sparkles,
};

interface StoryCardProps {
  card: Card;
  pill: Pill;
  line: string;
  /** The blurred picture behind the card. */
  cover: string | null;
  months: number[];
  type: ViewerType;
  shows: RecapSeries[];
  answer: number;
  picked: number | null;
  onPick: (id: number) => void;
}

export const StoryCard: React.FC<StoryCardProps> = ({ card, pill, line, cover, months, type, shows, answer, picked, onPick }) => {
  const TypeIcon = TYPE_ICONS[type];
  return (
    <div className="recap-card recap-story flex min-h-[27rem] flex-col items-center justify-center gap-4 rounded-2xl ui-card p-6 text-center animate-fade-in">
      <div aria-hidden="true" className="recap-backdrop">
        {cover && <ShimmerImage src={cover} alt="" fallbackIcon={<span />} className="recap-cover" />}
      </div>
      {card.id === 'guess' ? (
        <Guess shows={shows} answer={answer} picked={picked} onPick={onPick} />
      ) : (
        <>
          {pill === 'red' && <Art card={card.id} />}
          {card.id === 'type' && (pill === 'blue' || !RED_ART.type) && <TypeIcon aria-hidden="true" className="recap-pop h-20 w-20" strokeWidth={1.5} />}
          {card.id === 'month' && <Months months={months} />}
          <p className="flex flex-col gap-1">
            <span className={`recap-pop font-bold tabular-nums ${typeof card.big === 'number' ? 'text-8xl' : 'text-6xl leading-snug'}`}>
              {typeof card.big === 'number' ? <CountUp to={card.big} /> : card.big}
            </span>
            <span className="text-base text-white/80">{card.label}</span>
          </p>
        </>
      )}
      {(card.id !== 'guess' || picked !== null) && <p className="recap-line max-w-lg text-xl">{line}</p>}
      {card.detail && <p className="text-sm text-white/80">{card.detail}</p>}
    </div>
  );
};
