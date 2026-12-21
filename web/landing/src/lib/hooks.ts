import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';

/** True once the page has scrolled past `offset`. Passive listener, state changes only on edges. */
export function useScrolled(offset = 12) {
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => {
    let frame = 0;
    const update = () => {
      frame = 0;
      setScrolled(window.scrollY > offset);
    };
    const onScroll = () => {
      if (!frame) frame = window.requestAnimationFrame(update);
    };
    update();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => {
      window.removeEventListener('scroll', onScroll);
      if (frame) window.cancelAnimationFrame(frame);
    };
  }, [offset]);
  return scrolled;
}

/**
 * Reveals elements with [data-reveal] as they scroll into view.
 * Everything is visible by default (no JS, failed script, print, full-page
 * capture, reduced motion). Only after the script runs are nodes that start
 * below the fold marked `is-pending`, and `has-reveal` on <html> is the ready
 * class that lets the stylesheet animate them.
 */
export function useReveal() {
  useLayoutEffect(() => {
    const nodes = Array.from(document.querySelectorAll<HTMLElement>('[data-reveal]'));
    if (!nodes.length) return;
    if (!('IntersectionObserver' in window)) return;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const viewport = window.innerHeight;
    const pending = nodes.filter((node) => node.getBoundingClientRect().top > viewport * 0.92);
    if (!pending.length) return;
    pending.forEach((node) => node.classList.add('is-pending'));
    document.documentElement.classList.add('has-reveal');
    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.remove('is-pending');
            observer.unobserve(entry.target);
          }
        });
      },
      { rootMargin: '0px 0px -8% 0px', threshold: 0.08 },
    );
    pending.forEach((node) => observer.observe(node));
    return () => {
      observer.disconnect();
      pending.forEach((node) => node.classList.remove('is-pending'));
      document.documentElement.classList.remove('has-reveal');
    };
  }, []);
}

/**
 * The tagline reveal: each `.tagline-word` lights up as it crosses a trigger line at 60% of the
 * viewport, one IntersectionObserver for all words. Without JS, or with reduced motion, every word
 * is lit from the start.
 */
export function useWordReveal<T extends HTMLElement>() {
  const ref = useRef<T | null>(null);
  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    const words = Array.from(root.querySelectorAll<HTMLElement>('.tagline-word'));
    const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduce || !('IntersectionObserver' in window)) return;
    root.classList.add('is-armed');
    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          const target = entry.target as HTMLElement;
          // Lit once the word is above the trigger line; unlit again only when scrolled back below it.
          if (entry.isIntersecting || entry.boundingClientRect.top < 0) target.classList.add('is-lit');
          else target.classList.remove('is-lit');
        });
      },
      { rootMargin: '0px 0px -40% 0px', threshold: 0 },
    );
    words.forEach((word) => observer.observe(word));
    return () => {
      observer.disconnect();
      root.classList.remove('is-armed');
    };
  }, []);
  return ref;
}

/**
 * A picture switcher that never flashes. The chosen control updates at once; the picture swaps
 * only after the next image (the exact srcset candidate the page will use) has decoded, then
 * crossfades through the View Transitions API where it exists. The latest choice always wins.
 */
export function useCrossfade<T extends { id: string; src: string; srcSet: string }>(items: T[], sizes: string) {
  const [selected, setSelected] = useState(items[0].id);
  const [shownId, setShownId] = useState(items[0].id);
  const latest = useRef(items[0].id);

  const select = (id: string) => {
    const next = items.find((item) => item.id === id);
    if (!next || id === latest.current) return;
    latest.current = id;
    setSelected(id);
    const commit = () => {
      if (latest.current !== id) return;
      const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      if (!document.startViewTransition || reduce) {
        setShownId(id);
        return;
      }
      document.startViewTransition(() => flushSync(() => setShownId(id)));
    };
    const probe = new Image();
    probe.sizes = sizes;
    probe.srcset = next.srcSet;
    probe.src = next.src;
    probe.decode().then(commit, commit);
  };

  const shown = items.find((item) => item.id === shownId) ?? items[0];
  return { selected, shown, select };
}
