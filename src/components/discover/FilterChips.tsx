import React from 'react';
import { X } from 'lucide-react';
import { Button } from '../ui/Button';
import { chipLabel } from './options';
import type { FilterChip } from '../../lib/discoverView';
import { t } from '../../i18n';

interface FilterChipsProps {
  chips: FilterChip[];
  onRemove: (chip: FilterChip) => void;
  onClear: () => void;
}

export const FilterChips: React.FC<FilterChipsProps> = ({ chips, onRemove, onClear }) => {
  if (chips.length === 0) return null;
  return (
    <div role="group" aria-label={t('discover.activeFilters')} className="flex flex-wrap items-center gap-2">
      {chips.map((chip) => {
        const label = chipLabel(chip);
        return (
          <button
            key={`${chip.kind}:${chip.value}`}
            type="button"
            onClick={() => onRemove(chip)}
            aria-label={t('discover.removeFilter', { name: label })}
            className="ui-chip inline-flex h-7 max-w-[16rem] cursor-pointer items-center gap-1 rounded-sm bg-accent-tint px-3 text-xs text-accent-300 transition-colors hover:bg-accent-500/20"
          >
            <span className="truncate">{label}</span>
            <X aria-hidden="true" className="h-3 w-3 flex-shrink-0" />
          </button>
        );
      })}
      <Button variant="ghost" size="sm" onClick={onClear}>
        {t('discover.clearAll')}
      </Button>
    </div>
  );
};
