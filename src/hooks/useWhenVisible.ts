import { useEffect, useState } from 'react';

/** Calls `onVisible` when the element given the returned ref comes within `rootMargin` of the view. */
export function useWhenVisible(onVisible: () => void, enabled = true, rootMargin = '600px') {
  const [node, setNode] = useState<Element | null>(null);
  useEffect(() => {
    if (!node || !enabled) return;
    const observer = new IntersectionObserver((entries) => entries.some((e) => e.isIntersecting) && onVisible(), {
      // The page scrolls in <main>; against the window the margin would be clipped away by it.
      root: node.closest('main'),
      rootMargin,
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [node, enabled, onVisible, rootMargin]);
  return setNode;
}
