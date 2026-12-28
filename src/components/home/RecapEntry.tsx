/** The ways into the yearly recap: a Home card and a link in Library › History (stats), both only in its weeks. */
import React, { useState } from 'react';
import { Link } from 'react-router';
import { Sparkles, X } from 'lucide-react';
import { useRecap } from '../../hooks/useRecap';
import { usePlayful } from '../../hooks/useSettings';
import { buildRecap, MIN_EPISODES, recapWindowYear } from '../../lib/recap';
import { t } from '../../i18n';
import { Button } from '../ui/Button';

const DISMISSED_KEY = 'anix-recap-dismissed';

function dismissedYear(): string | null {
  try {
    return window.localStorage.getItem(DISMISSED_KEY);
  } catch {
    return null;
  }
}

/** The year to offer a recap for, or null (outside its weeks, or too little watched). */
function useOfferedYear(): number | null {
  const year = recapWindowYear(new Date());
  const data = useRecap(year ?? 0, year !== null).data;
  return year !== null && data && buildRecap(data.events, year).episodes >= MIN_EPISODES ? year : null;
}

const LINK_CLASS = 'rounded-sm text-[13px] font-medium text-accent-300 hover:text-accent-200';

export const RecapLink: React.FC = () => {
  if (useOfferedYear() === null) return null;
  return (
    <Link to="/recap" className={`self-start ${LINK_CLASS}`}>
      {t('recap.open')}
    </Link>
  );
};

export const RecapHomeCard: React.FC = () => {
  const year = useOfferedYear();
  const playful = usePlayful();
  const [dismissed, setDismissed] = useState(dismissedYear);
  if (year === null || !playful || dismissed === String(year)) return null;
  const dismiss = () => {
    setDismissed(String(year));
    try {
      window.localStorage.setItem(DISMISSED_KEY, String(year));
    } catch {
      // Storage can be unavailable; the card then stays away for this visit only.
    }
  };
  return (
    <section aria-labelledby="recap-card-title" className="flex items-center gap-4 rounded-xl ui-card bg-bg-card p-4">
      <Sparkles aria-hidden="true" className="h-6 w-6 flex-shrink-0 text-accent-400" />
      <div className="flex min-w-0 flex-1 flex-col">
        <h2 id="recap-card-title" className="text-sm font-semibold text-text-primary">
          {t('recap.homeTitle', { year })}
        </h2>
        <p className="text-xs text-text-muted">{t('recap.homeHint')}</p>
      </div>
      <Link to="/recap" className={LINK_CLASS}>
        {t('recap.open')}
      </Link>
      <Button icon size="sm" variant="ghost" aria-label={t('recap.dismiss')} title={t('recap.dismiss')} onClick={dismiss}>
        <X aria-hidden="true" className="h-4 w-4" />
      </Button>
    </section>
  );
};
