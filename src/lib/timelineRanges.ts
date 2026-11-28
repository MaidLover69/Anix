import type { SkipTimes } from '../types';

export interface TimelineRange {
  kind: 'intro' | 'outro' | 'recap';
  start: number;
  end: number;
}

/** The opening, ending and recap to tint on the seek bar, in time order, cut to the duration; empty ones are left out. */
export function timelineRanges(skip: SkipTimes | null | undefined, duration: number): TimelineRange[] {
  if (!skip || !(duration > 0)) return [];
  const ranges: TimelineRange[] = [];
  const add = (kind: TimelineRange['kind'], start: number | null, end: number | null) => {
    if (start === null || end === null || !Number.isFinite(start) || !Number.isFinite(end)) return;
    const from = Math.max(0, start);
    const to = Math.min(duration, end);
    if (to > from) ranges.push({ kind, start: from, end: to });
  };
  add('intro', skip.intro_start, skip.intro_end);
  add('outro', skip.outro_start, skip.outro_end);
  add('recap', skip.recap_start ?? null, skip.recap_end ?? null);
  return ranges.sort((a, b) => a.start - b.start);
}

/** The range `time` is inside (its start counts, its end does not). */
export function rangeAt(ranges: TimelineRange[], time: number): TimelineRange | null {
  return ranges.find((range) => time >= range.start && time < range.end) ?? null;
}

/** A chapter of a local file (embedded mpv reads them; streams have none). */
export interface Chapter {
  title: string;
  time: number;
}

/** Where to draw ticks: chapter starts inside the episode (the first chapter's start is no tick). */
export function chapterTicks(chapters: Chapter[], duration: number): number[] {
  if (!(duration > 0)) return [];
  return chapters.map((c) => c.time).filter((time) => time > 0 && time < duration).sort((a, b) => a - b);
}

/** The index of the chapter `time` is in, or -1. */
export function chapterAt(chapters: Chapter[], time: number): number {
  let found = -1;
  chapters.forEach((chapter, index) => {
    if (chapter.time <= time) found = index;
  });
  return found;
}
