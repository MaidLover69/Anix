import React, { useMemo, useRef, useState } from 'react';
import { Row, Section } from './SettingsLayout';
import { Button } from '../ui/Button';
import { useSaveSettings } from '../../hooks/useSettings';
import { useShortcutOverrides } from '../../hooks/useShortcuts';
import { comboOf, effectiveCombo, type Scope, type ShortcutAction } from '../../lib/shortcuts';
import { ACTIONS, workingOverrides, conflictsFor, formatCombo, validCombo, resetAll, resetBinding, setBinding } from '../../lib/shortcutsFull';
import { t, locale, type TKey } from '../../i18n';

const GROUPS: { scope: Scope; title: TKey }[] = [
  { scope: 'global', title: 'hotkeyCheatSheet.app' },
  { scope: 'player', title: 'hotkeyCheatSheet.player' },
];

const nameOf = (a: ShortcutAction) => {
  const name = t(a.settingsLabel ?? a.label);
  return a.sign ? t('shortcuts.nameWithSign', { name, sign: a.sign }) : name;
};

// Intl.ListFormat is in the webview but not in this project's TypeScript lib.
type ListFormatCtor = new (locale: string, options: { type: 'conjunction' }) => { format(items: string[]): string };
const listOf = (items: string[]) => new (Intl as unknown as { ListFormat: ListFormatCtor }).ListFormat(locale(), { type: 'conjunction' }).format(items);

const KEYCAP_CLASS =
  'flex h-8 min-w-24 items-center justify-center gap-1 rounded-md border border-border-strong bg-bg-input px-2 text-xs text-text-primary cursor-pointer transition-colors hover:bg-ink/10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent-500';

/** Settings › Shortcuts: every action with its key; pick one and press the new key. */
export const ShortcutsSection: React.FC = () => {
  const stored = useShortcutOverrides();
  const overrides = useMemo(() => workingOverrides(stored), [stored]);
  const save = useSaveSettings();
  const [recording, setRecording] = useState<string | null>(null);
  // Why the last key was not taken: it cannot be used here, or another action has it.
  const [problem, setProblem] = useState<{ id: string; text: string } | null>(null);
  // Space is bound on key down; its key up must not press the button again.
  const swallowKeyUp = useRef(false);
  const change = (next: typeof overrides) => save.mutate({ shortcuts: next });

  const onRecordKey = (e: React.KeyboardEvent, action: ShortcutAction) => {
    if (recording !== action.id) return;
    // The app's own key handlers must not act while a key is being picked.
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') return setRecording(null);
    if (e.key === 'Backspace' || e.key === 'Delete') {
      change(setBinding(overrides, action.id, null));
      return setRecording(null);
    }
    const combo = comboOf(e.nativeEvent);
    if (!combo) return;
    if (!validCombo(combo, action.scope)) {
      return setProblem({ id: action.id, text: t(action.scope === 'player' ? 'shortcuts.invalidPlayer' : 'shortcuts.invalidGlobal') });
    }
    // Not stored while another action has the key: it would not work, and this list shows what works.
    const clashes = conflictsFor(action.id, combo, overrides);
    swallowKeyUp.current = e.key === ' ';
    if (clashes.length) setProblem({ id: action.id, text: t('shortcuts.conflict', { actions: listOf(clashes.map(nameOf)) }) });
    else {
      change(setBinding(overrides, action.id, combo));
      setProblem(null);
    }
    setRecording(null);
  };

  const row = (action: ShortcutAction) => {
    const combo = effectiveCombo(ACTIONS, action.id, overrides);
    const bad = problem?.id === action.id ? problem.text : undefined;
    const isRecording = recording === action.id;
    const name = nameOf(action);
    return (
      <Row key={action.id} label={name} hint={bad} keywords={combo ? formatCombo(combo).join(' ') : undefined}>
        {({ hintId }) => (
          <div className="flex items-center gap-1">
            {action.fixed ? (
              <span className="flex h-8 min-w-24 items-center justify-center text-xs text-text-muted" >
                {formatCombo(action.combo).join('+')}
              </span>
            ) : (
              <button
                type="button"
                className={KEYCAP_CLASS}
                aria-label={t(isRecording ? 'shortcuts.pressKey' : 'shortcuts.change', { action: name })}
                aria-describedby={hintId}
                onClick={() => {
                  setProblem(null);
                  setRecording(isRecording ? null : action.id);
                }}
                onKeyDown={(e) => onRecordKey(e, action)}
                onKeyUp={(e) => {
                  if (swallowKeyUp.current && e.key === ' ') {
                    e.preventDefault();
                    swallowKeyUp.current = false;
                  }
                }}
                onBlur={() => setRecording((r) => (r === action.id ? null : r))}
              >
                {isRecording ? (
                  <span className="text-accent-300">{t('shortcuts.recording')}</span>
                ) : combo ? (
                  formatCombo(combo).map((key, i) => (
                    <React.Fragment key={key}>
                      {i > 0 && <span className="text-text-muted">+</span>}
                      <kbd className="font-sans font-medium">{key}</kbd>
                    </React.Fragment>
                  ))
                ) : (
                  <span className="text-text-muted">{t('shortcuts.unbound')}</span>
                )}
              </button>
            )}
            {action.id in overrides && (
              <Button variant="ghost" size="sm" aria-label={t('shortcuts.resetOne', { action: name })} onClick={() => change(resetBinding(overrides, action.id))}>
                {t('shortcuts.reset')}
              </Button>
            )}
          </div>
        )}
      </Row>
    );
  };

  return (
    <Section title={t('settingsLayout.shortcuts')} id="shortcuts">
      <Row label={t('shortcuts.resetAll')} hint={t('shortcuts.hint')}>
        {() => (
          <Button variant="secondary" size="sm" disabled={Object.keys(overrides).length === 0} onClick={() => change(resetAll())}>
            {t('shortcuts.reset')}
          </Button>
        )}
      </Row>
      {GROUPS.map((group) => (
        <React.Fragment key={group.scope}>
          <h3 className="mt-3 text-[11px] font-semibold uppercase tracking-wider text-text-muted">{t(group.title)}</h3>
          {ACTIONS.filter((a) => a.scope === group.scope).map(row)}
        </React.Fragment>
      ))}
    </Section>
  );
};
