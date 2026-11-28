import React, { useEffect, useRef, useState } from 'react';
import { Moon, X } from 'lucide-react';
import { formatSleepLeft, sleepDue, sleepLeftMs } from '../../lib/sleepTimer';
import type { SleepTimer } from '../../lib/sleepTimer';
import { t } from '../../i18n';

/** Calls `onDue` once when a minutes timer runs out; the caller pauses and clears it. */
export function useSleepDue(timer: SleepTimer, onDue: () => void) {
  const onDueRef = useRef(onDue);
  onDueRef.current = onDue;
  useEffect(() => {
    if (timer?.kind !== 'minutes') return;
    const check = () => {
      if (sleepDue(timer, Date.now())) {
        window.clearInterval(id);
        onDueRef.current();
      }
    };
    const id = window.setInterval(check, 1000);
    check();
    return () => window.clearInterval(id);
  }, [timer]);
}

interface SleepChipProps {
  timer: SleepTimer;
  onCancel: () => void;
}

/** "Sleep 12:34" (or "Sleep: end of episode") in the top bar, with a button that cancels it. */
export const SleepChip: React.FC<SleepChipProps> = ({ timer, onCancel }) => {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (timer?.kind !== 'minutes') return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [timer]);
  if (!timer) return null;
  const left = sleepLeftMs(timer, now);
  const text = left === null ? t('playerEnd.sleepAtEnd') : t('playerEnd.sleepLeft', { time: formatSleepLeft(left) });
  return (
    <span className="inline-flex h-9 items-center gap-1 rounded-md bg-white/10 ps-2 pe-0.5 text-[13px] tabular-nums text-white">
      <Moon aria-hidden="true" className="h-3.5 w-3.5" />
      <span>{text}</span>
      <button
        type="button"
        aria-label={t('playerEnd.sleepCancel')}
        title={t('playerEnd.sleepCancel')}
        onClick={onCancel}
        className="inline-flex h-7 w-7 items-center justify-center rounded cursor-pointer transition-colors hover:bg-white/15"
      >
        <X aria-hidden="true" className="h-3.5 w-3.5" />
      </button>
    </span>
  );
};
