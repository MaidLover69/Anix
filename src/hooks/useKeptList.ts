import { useEffect, useState } from 'react';
import { useProgressiveList } from './useProgressiveList';

const STEP = 60;
/** How far each list was opened, so a restored scroll position still has its rows. */
const opened = new Map<string, number>();

/** [`useProgressiveList`] that comes back after Back as long as it was left; `key` names the list and its filters. */
export function useKeptList<T>(items: T[], key: string) {
  const [step] = useState(() => Math.max(STEP, opened.get(key) ?? 0));
  const list = useProgressiveList(items, step, key);
  const count = list.visible.length;
  useEffect(() => {
    if (count > 0) opened.set(key, count);
  }, [key, count]);
  return list;
}
