import React from 'react';
import clsx from 'clsx';
import { Check, X } from 'lucide-react';
import { t } from '../../i18n';

export type CycleState = 'off' | 'include' | 'exclude';

/** A genre or theme: click to include, again to leave out, again to clear. */
export const CycleChip: React.FC<{ label: string; state: CycleState; onClick: () => void }> = ({ label, state, onClick }) => (
  <button
    type="button"
    onClick={onClick}
    aria-label={
      state === 'off' ? label : t(state === 'include' ? 'discover.genreIncluded' : 'discover.genreLeftOut', { genre: label })
    }
    title={t(state === 'off' ? 'discover.clickToInclude' : state === 'include' ? 'discover.clickToLeaveOut' : 'discover.clickToClear')}
    className={clsx(
      'ui-chip inline-flex h-7 cursor-pointer items-center gap-1 whitespace-nowrap rounded-sm px-3 text-xs transition-colors select-none',
      state === 'include' && 'bg-accent-tint text-accent-300',
      state === 'exclude' && 'bg-state-error/15 text-state-error line-through',
      state === 'off' && 'bg-bg-elevated text-text-secondary hover:text-text-primary'
    )}
  >
    {state === 'include' && <Check aria-hidden="true" className="h-3 w-3" />}
    {state === 'exclude' && <X aria-hidden="true" className="h-3 w-3" />}
    {label}
  </button>
);

export const cycleState = (value: string, wanted: string[] = [], leftOut: string[] = []): CycleState =>
  wanted.includes(value) ? 'include' : leftOut.includes(value) ? 'exclude' : 'off';
