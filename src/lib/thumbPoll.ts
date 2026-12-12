/** First wait between asks, and the longest one; the wait grows by half each time. */
const FIRST_MS = 4000;
const LONGEST_MS = 20000;
/** The backend run may take max(120 s, duration / 4) plus its 30 s probe; this is the margin on top. */
const MARGIN_S = 60;
/** Without a known duration, wait as long as a two-hour film would need. */
const UNKNOWN_DURATION_S = 7200;

/** How long to keep asking for sheets that are still being made. */
export function pollBudgetMs(durationS: number | undefined): number {
  const d = durationS !== undefined && Number.isFinite(durationS) && durationS > 0 ? durationS : UNKNOWN_DURATION_S;
  return (Math.max(120, d / 4) + 30 + MARGIN_S) * 1000;
}

/** The wait before ask number `asks + 1` (asks done so far, at least 1), or false once the budget is spent. */
export function nextPollMs(asks: number, durationS: number | undefined): number | false {
  let waited = 0;
  let wait = FIRST_MS;
  for (let i = 1; i < asks; i++) {
    waited += wait;
    wait = Math.min(wait * 1.5, LONGEST_MS);
  }
  return waited + wait > pollBudgetMs(durationS) ? false : wait;
}
