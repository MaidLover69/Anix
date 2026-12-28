/** This year's idea (2026): the choice between the blue and the red pill, drawn in CSS. */
import React, { useEffect, useRef } from 'react';
import { t } from '../../i18n';
import type { Pill } from './lines';
import './recap.css';

const PILLS = [
  { pill: 'blue', name: 'recap.blueName', hint: 'recap.blueHint' },
  { pill: 'red', name: 'recap.redName', hint: 'recap.redHint' },
] as const;

export const PillChoice: React.FC<{ last: Pill | null; onChoose: (pill: Pill) => void }> = ({ last, onChoose }) => {
  const lastRef = useRef<HTMLButtonElement>(null);
  useEffect(() => lastRef.current?.focus(), []);
  return (
    <div className="flex flex-col items-center gap-6">
      <p className="text-sm text-text-secondary">{t('recap.choose')}</p>
      <div className="flex flex-wrap justify-center gap-6">
        {PILLS.map(({ pill, name, hint }) => (
          <button
            key={pill}
            ref={pill === last ? lastRef : undefined}
            type="button"
            data-pill={pill}
            onClick={() => onChoose(pill)}
            className="recap-choice flex w-60 cursor-pointer flex-col items-center gap-3 rounded-2xl ui-card bg-bg-card px-6 py-8"
          >
            <span aria-hidden="true" className="recap-pill" />
            <span className="text-lg font-semibold text-text-primary">{t(name)}</span>
            <span className="text-xs text-text-muted">{t(hint)}</span>
          </button>
        ))}
      </div>
    </div>
  );
};
