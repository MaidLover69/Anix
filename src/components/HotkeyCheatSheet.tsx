import React from 'react';
import { Modal } from './ui/Modal';
import { t, type TKey } from '../i18n';
import { useMemeLevel } from '../hooks/useSettings';
import { Meme, type MemeSpot } from './meme/Meme';
import type { Scope } from '../lib/shortcuts';
import { workingOverrides, formatCombo, rowsFor } from '../lib/shortcutsFull';
import { useShortcutOverrides } from '../hooks/useShortcuts';

interface HotkeyCheatSheetProps {
  isOpen: boolean;
  onClose: () => void;
}

interface ShortcutGroup {
  title: TKey;
  scope: Scope;
}

const GROUPS: ShortcutGroup[] = [
  { title: 'hotkeyCheatSheet.app', scope: 'global' },
  { title: 'hotkeyCheatSheet.player', scope: 'player' },
];

/** Meme mode › High: the rows that have a meme. */
const ROW_MEME: Partial<Record<TKey, MemeSpot>> = {
  'hotkeyCheatSheet.holdFast': 'holdSpace',
  'hotkeyCheatSheet.speedStep': 'bracket',
};

const Key: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <kbd className="inline-flex h-6 min-w-6 items-center justify-center rounded-sm border border-b-2 border-border-strong bg-bg-input px-1.5 font-sans text-[11px] font-medium text-text-primary">
    {children}
  </kbd>
);

export const HotkeyCheatSheet: React.FC<HotkeyCheatSheetProps> = ({ isOpen, onClose }) => {
  const memeLevel = useMemeLevel();
  const stored = useShortcutOverrides();
  const overrides = React.useMemo(() => workingOverrides(stored), [stored]);
  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title={
        <Meme
          spot="scTitle"
          plain={t('hotkeyCheatSheet.title')}
          medium={memeLevel === 'medium' ? t('fun.shortcutsTitle') : undefined}
        />
      }
      size="2xl"
    >
      {/* Two cards side by side: the short App list, then the Player list. Keys are the user's own. */}
      <div className="grid max-h-[65vh] grid-cols-1 items-start gap-3 overflow-y-auto pe-1 min-[820px]:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        {GROUPS.map((group) => (
          <section key={group.scope} className="flex flex-col gap-1 rounded-xl ui-card bg-bg-card px-4 py-3">
            <h3 className="text-[11px] font-semibold uppercase tracking-wider text-text-muted">
              {t(group.title)}
            </h3>
            <dl className="flex flex-col">
              {rowsFor(group.scope, overrides).map((row) => {
                const meme = ROW_MEME[row.label];
                return (
                  <div
                    key={row.label}
                    className="flex items-center justify-between gap-4 border-b border-border py-2 last:border-b-0"
                  >
                    <dt className="text-[13px] text-text-secondary">
                      {meme ? <Meme spot={meme} plain={t(row.label)} /> : t(row.label)}
                    </dt>
                    <dd className="flex flex-shrink-0 items-center gap-1.5">
                      {row.combos.length === 0 && <span className="text-xs text-text-muted">{t('shortcuts.unbound')}</span>}
                      {row.combos.map((combo, index) => (
                        <React.Fragment key={combo}>
                          {index > 0 && <span className="text-xs text-text-muted">{t('hotkeyCheatSheet.or')}</span>}
                          <span className="flex items-center gap-0.5">
                            {row.hold && combo === 'Space' ? (
                              <Key>{t('hotkeyCheatSheet.holdSpace')}</Key>
                            ) : (
                              formatCombo(combo).map((key, keyIndex) => (
                                <React.Fragment key={key}>
                                  {keyIndex > 0 && <span className="text-xs text-text-muted">+</span>}
                                  <Key>{key}</Key>
                                </React.Fragment>
                              ))
                            )}
                          </span>
                        </React.Fragment>
                      ))}
                    </dd>
                  </div>
                );
              })}
            </dl>
          </section>
        ))}
      </div>
    </Modal>
  );
};

export default HotkeyCheatSheet;
