import { Icon, type IconName } from './Icon';
import { MotifMark } from './MotifMark';
import { useTv } from '../lib/store';
import type { Screen } from '../lib/types';

const items: Array<{ screen: Screen; label: string; icon: IconName; owns: Screen[] }> = [
  { screen: 'home', label: 'Home', icon: 'home', owns: ['home'] },
  { screen: 'remote', label: 'Remote', icon: 'remote', owns: ['remote'] },
  { screen: 'motif', label: 'Motif', icon: 'sparkle', owns: ['motif'] },
  { screen: 'designs', label: 'Designs', icon: 'palette', owns: ['designs', 'design-editor'] },
  {
    screen: 'more',
    label: 'More',
    icon: 'settings',
    owns: ['more', 'cleanup', 'library', 'settings', 'home-layout', 'routines'],
  },
];

export function TabBar({
  current,
  onNavigate,
}: {
  current: Screen;
  onNavigate: (screen: Screen) => void;
}) {
  const { status } = useTv();
  const motif = Boolean(status?.capabilities.motif);
  return (
    <nav className="tabbar" aria-label="Screens">
      <div className="tabbar-inner">
        {items
          .filter((item) => item.screen !== 'motif' || motif)
          .map((item) => {
            const active = item.owns.includes(current);
            return (
              <button
                key={item.screen}
                type="button"
                className={`tab ${active ? 'is-active' : ''}`}
                aria-current={active ? 'page' : undefined}
                onClick={() => onNavigate(item.screen)}
              >
                <span className="tab-icon">
                  {item.screen === 'motif' ? (
                    <MotifMark size={21} />
                  ) : (
                    <Icon name={item.icon} size={21} strokeWidth={active ? 2 : 1.65} />
                  )}
                </span>
                <span className="tab-label">{item.label}</span>
              </button>
            );
          })}
      </div>
    </nav>
  );
}
