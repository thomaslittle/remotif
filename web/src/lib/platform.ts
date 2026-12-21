// Browser shell glue that is deliberately not part of the network transport:
// service-worker registration and the theme attribute. A native shell replaces
// both without changing screens.

import type { ThemeChoice } from './types';

const THEME_KEY = 'remotif.theme.v1';

export function registerServiceWorker(): void {
  if (!import.meta.env.PROD) return;
  if (!('serviceWorker' in navigator)) return;
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('/sw.js').catch(() => {
      // The app still works online when installation is unavailable.
    });
  });
}

export function readTheme(): ThemeChoice {
  try {
    const value = localStorage.getItem(THEME_KEY);
    if (value === 'light' || value === 'dark' || value === 'system') return value;
  } catch {
    // Default below.
  }
  return 'system';
}

export function applyTheme(choice: ThemeChoice): void {
  const root = document.documentElement;
  if (choice === 'system') {
    delete root.dataset.theme;
  } else {
    root.dataset.theme = choice;
  }
  try {
    localStorage.setItem(THEME_KEY, choice);
  } catch {
    // Theme simply does not persist.
  }
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) {
    meta.setAttribute('content', choice === 'light' ? '#f2ede5' : '#14110d');
  }
}

export function isStandalone(): boolean {
  return (
    window.matchMedia?.('(display-mode: standalone)').matches === true ||
    (navigator as Navigator & { standalone?: boolean }).standalone === true
  );
}

/**
 * Keeps focused form fields visible above the on-screen keyboard.
 *
 * The viewport meta asks Chromium to resize the layout (`interactive-widget=resizes-content`), so
 * the app grid shrinks with the keyboard. Safari only shrinks the visual viewport, so the keyboard
 * height is also measured from `visualViewport` and exposed as `--kb` plus an `is-keyboard` class
 * on <html>; the tab bar steps aside while typing and the focused field is scrolled into view.
 */
export function watchKeyboard(): void {
  const root = document.documentElement;
  const viewport = window.visualViewport;
  const editable = (node: EventTarget | null): node is HTMLElement =>
    node instanceof HTMLElement &&
    (node.isContentEditable ||
      node.tagName === 'TEXTAREA' ||
      (node.tagName === 'INPUT' &&
        !['button', 'checkbox', 'radio', 'range', 'color', 'submit', 'reset', 'file'].includes(
          (node as HTMLInputElement).type,
        )));

  const touch = window.matchMedia?.('(pointer: coarse)').matches === true;
  let typing = false;
  const sync = () => {
    const inset = viewport ? Math.max(0, window.innerHeight - viewport.height - viewport.offsetTop) : 0;
    root.style.setProperty('--kb', `${Math.round(inset)}px`);
    root.classList.toggle('is-keyboard', touch && typing);
  };

  viewport?.addEventListener('resize', sync);
  viewport?.addEventListener('scroll', sync);
  document.addEventListener('focusin', (event) => {
    if (!editable(event.target)) return;
    typing = true;
    sync();
    const field = event.target;
    // Wait for the keyboard animation, then bring the field (and its label) into view.
    window.setTimeout(() => {
      if (document.activeElement !== field) return;
      field.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }, 320);
  });
  document.addEventListener('focusout', (event) => {
    if (!editable(event.target)) return;
    typing = false;
    window.setTimeout(sync, 60);
  });
  sync();
}
