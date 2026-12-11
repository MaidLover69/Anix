import { useSyncExternalStore } from 'react';
import { createRemovalQueue } from '../lib/removalQueue';
import { useUIStore } from '../stores/uiStore';
import { errorMessage } from '../components/ui/ErrorState';
import { t } from '../i18n';

let snapshot: string[] = [];
const listeners = new Set<() => void>();
const queue = createRemovalQueue((keys) => {
  snapshot = keys;
  listeners.forEach((listener) => listener());
});

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

// Closing or reloading the window commits what is waiting (best effort; if the app is gone first, the removal just does not happen).
if (typeof window !== 'undefined') window.addEventListener('pagehide', () => void queue.flush());

/** Keys of removals that are shown as done but not yet committed (the UI hides them). */
export const usePendingRemovals = () => useSyncExternalStore(subscribe, () => snapshot);

/** Takes back a waiting removal (also before an add of the same item, so the later commit cannot undo it). */
export const cancelRemoval = (key: string) => queue.cancel(key);

interface RemoveWithUndo {
  key: string;
  /** The toast text, e.g. "Removed X from your list". */
  title: string;
  /** The toast title if the real removal fails. */
  errorTitle: string;
  /** The real removal; runs when the toast closes without Undo. */
  commit: () => Promise<unknown>;
  /** Runs after a successful commit (refetch the lists). */
  onCommitted?: () => void;
}

/** The item disappears from the UI at once; the backend removal waits for the toast to close, and Undo cancels it. */
export function removeWithUndo({ key, title, errorTitle, commit, onCommitted }: RemoveWithUndo) {
  const { showToast } = useUIStore.getState();
  const token = queue.schedule(
    key,
    async () => {
      await commit();
      onCommitted?.();
    },
    (err) => {
      onCommitted?.();
      showToast({ type: 'error', title: errorTitle, message: errorMessage(err) });
    }
  );
  showToast({
    type: 'info',
    title,
    duration: 6000,
    action: {
      label: t('undo.undo'),
      onSelect: () => {
        queue.cancel(key, token);
      },
    },
    onClose: () => void queue.commitNow(key, token),
  });
}
