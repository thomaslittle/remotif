import { useEffect, useState } from 'react';
import type { Screen } from './types';

const SCREENS: Screen[] = [
  'home',
  'remote',
  'cleanup',
  'library',
  'settings',
  'designs',
  'home-layout',
  'routines',
  'motif',
  'design-editor',
  'more',
];

function parse(hash: string): Screen {
  const value = hash.replace(/^#\/?/, '').split('?')[0];
  return (SCREENS as string[]).includes(value) ? (value as Screen) : 'home';
}

export function useScreen(): [Screen, (screen: Screen) => void] {
  const [screen, setScreen] = useState<Screen>(() => parse(window.location.hash));

  useEffect(() => {
    const onChange = () => setScreen(parse(window.location.hash));
    window.addEventListener('hashchange', onChange);
    return () => window.removeEventListener('hashchange', onChange);
  }, []);

  const navigate = (next: Screen) => {
    const canonical = next === 'home' ? '#home' : `#${next}`;
    if (window.location.hash !== canonical) {
      window.location.hash = canonical;
    }
    setScreen(next);
  };

  return [screen, navigate];
}
