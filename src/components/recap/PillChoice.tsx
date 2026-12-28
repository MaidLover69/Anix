/** This year's idea (2026): the choice between the blue and the red pill, drawn in CSS. */
import React, { useEffect, useRef } from 'react';
import { t } from '../../i18n';
import type { Pill } from './lines';
import './recap.css';

const PILLS = [
  { pill: 'blue', name: 'recap.blueName' },
  { pill: 'red', name: 'recap.redName' },
] as const;

export const PillChoice: React.FC<{ last: Pill | null; onChoose: (pill: Pill) => void }> = ({ last, onChoose }) => {
  const lastRef = useRef<HTMLButtonElement>(null);
  useEffect(() => lastRef.current?.focus(), []);
  return (
    <div className="flex flex-wrap justify-center gap-6 py-6">
      {PILLS.map(({ pill, name }) => (
        <button
          key={pill}
          ref={pill === last ? lastRef : undefined}
          type="button"
          data-pill={pill}
          aria-label={t(name)}
          onClick={() => onChoose(pill)}
          className="recap-choice flex h-44 w-60 cursor-pointer items-center justify-center rounded-2xl ui-card bg-bg-card"
        >
          <span aria-hidden="true" className="recap-pill" />
        </button>
      ))}
    </div>
  );
};
