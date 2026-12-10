/**
 * Removals that wait for an Undo toast. `schedule` only records the removal; the toast closing
 * (or the page hiding) calls `commitNow` / `flush`, and Undo calls `cancel`, so a cancelled
 * removal never reaches the backend. If the app dies first the removal simply does not happen:
 * nothing is lost. Pure (no timers, no React) so node can test it.
 */
interface Pending {
  commit: () => Promise<unknown> | void;
  onError?: (error: Error) => void;
}

export function createRemovalQueue(onChange: (keys: string[]) => void) {
  const pending = new Map<string, Pending>();
  const changed = () => onChange([...pending.keys()]);

  const commitNow = async (key: string): Promise<boolean> => {
    const item = pending.get(key);
    if (!item) return false;
    pending.delete(key);
    changed();
    try {
      await item.commit();
    } catch (error) {
      item.onError?.(error instanceof Error ? error : new Error(String(error)));
    }
    return true;
  };

  return {
    /** Replaces a removal already waiting under the same key. */
    schedule(key: string, commit: Pending['commit'], onError?: Pending['onError']) {
      pending.set(key, { commit, onError });
      changed();
    },
    cancel(key: string): boolean {
      const had = pending.delete(key);
      if (had) changed();
      return had;
    },
    commitNow,
    async flush() {
      await Promise.all([...pending.keys()].map(commitNow));
    },
    has: (key: string) => pending.has(key),
    keys: () => [...pending.keys()],
  };
}
