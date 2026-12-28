/**
 * Removals that wait for an Undo toast. `schedule` only records the removal; the toast closing
 * (or the page hiding) calls `commitNow` / `flush`, and Undo calls `cancel`, so a cancelled
 * removal never reaches the backend. If the app dies first the removal simply does not happen:
 * nothing is lost. Pure (no timers, no React) so node can test it.
 */
interface Pending {
  token: number;
  commit: () => Promise<unknown> | void;
  onError?: (error: Error) => void;
}

export function createRemovalQueue(onChange: (keys: string[]) => void) {
  const pending = new Map<string, Pending>();
  let counter = 0;
  // Keys whose commit is running: still listed, so nothing shows up again halfway through.
  const committing: string[] = [];
  const changed = () => onChange([...pending.keys(), ...committing]);

  // A token ties a toast to its own schedule: a stale toast never acts on a newer removal of the same item.
  const commitNow = async (key: string, token?: number): Promise<boolean> => {
    const item = pending.get(key);
    if (!item || (token !== undefined && item.token !== token)) return false;
    pending.delete(key);
    committing.push(key);
    try {
      await item.commit();
    } catch (error) {
      item.onError?.(error instanceof Error ? error : new Error(String(error)));
    } finally {
      committing.splice(committing.indexOf(key), 1);
      changed();
    }
    return true;
  };

  return {
    /** Replaces a removal already waiting under the same key; returns its token. */
    schedule(key: string, commit: Pending['commit'], onError?: Pending['onError']): number {
      const token = ++counter;
      pending.set(key, { token, commit, onError });
      changed();
      return token;
    },
    cancel(key: string, token?: number): boolean {
      const item = pending.get(key);
      if (!item || (token !== undefined && item.token !== token)) return false;
      pending.delete(key);
      changed();
      return true;
    },
    commitNow,
    async flush() {
      await Promise.all([...pending.keys()].map((key) => commitNow(key)));
    },
    has: (key: string) => pending.has(key),
    keys: () => [...pending.keys()],
  };
}
