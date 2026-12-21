import { Icon, type IconName } from '../components/Icon';
import { useTv } from '../lib/store';
import type { Screen } from '../lib/types';

export function MoreScreen({ onNavigate }: { onNavigate: (screen: Screen) => void }) {
  const { status } = useTv();
  const caps = status?.capabilities;

  const items: Array<{
    screen: Screen;
    title: string;
    body: string;
    icon: IconName;
    ready: boolean;
  }> = [
    {
      screen: 'designs',
      title: 'Launcher designs',
      body: 'Whole-Home looks, previewed first. Exact design and screensaver backup, one-tap undo.',
      icon: 'palette',
      ready: Boolean(caps?.designs),
    },
    {
      screen: 'home-layout',
      title: 'Live Home layout',
      body: 'Clock, colors, quote and backdrop under a design — or as the classic Home.',
      icon: 'layers',
      ready: Boolean(caps?.home),
    },
    {
      screen: 'routines',
      title: 'Routines',
      body: 'Animation speed and the screensaver switch, with the exact previous values saved.',
      icon: 'bolt',
      ready: Boolean(caps?.routines),
    },
    {
      screen: 'cleanup',
      title: 'Clean up',
      body: 'Turn off optional apps with an exact inventory, preview plan and undo.',
      icon: 'sparkle',
      ready: Boolean(caps?.cleanup),
    },
    {
      screen: 'library',
      title: 'Health & apps',
      body: 'Storage, memory, network, temperature and the apps installed on the TV.',
      icon: 'library',
      ready: true,
    },
    {
      screen: 'settings',
      title: 'Settings',
      body: 'Connection, pairing, appearance, capabilities and versions.',
      icon: 'settings',
      ready: true,
    },
  ];

  return (
    <div className="screen screen-more">
      <header className="page-head">
        <h1 className="screen-title">More</h1>
        <p className="sub">Everything the bridge can do, without hiding what needs the desktop.</p>
      </header>

      <div className="more-grid">
        {items.map((item) => (
          <button
            key={item.screen}
            type="button"
            className="more-card"
            onClick={() => onNavigate(item.screen)}
            disabled={!item.ready}
          >
            <span className={`feature-icon ${item.ready ? 'is-amber' : ''}`}>
              <Icon name={item.icon} size={21} />
            </span>
            <span className="more-card-body">
              <strong>{item.title}</strong>
              <span>{item.body}</span>
            </span>
            <span className="more-card-tail">
              {item.ready ? <Icon name="chevron" size={16} /> : <em>Desktop</em>}
            </span>
          </button>
        ))}
      </div>

      <section className="settings-group">
        <div className="settings-head">
          <h2>Honest limits</h2>
          <span className="settings-meta">This bridge</span>
        </div>
        <div className="settings-card">
          <p className="settings-copy">
            The phone's live picture is view-only: the TV's own H.264 stream when the browser can
            decode it, JPEG frames otherwise. Interactive mirroring and app APK installs stay in the
            desktop app; installs need a reviewed package file on the computer.
          </p>
          <p className="settings-note">
            Designs, Home and routines need a real TV and Remotif Home 5+ for whole-Home looks.
            Motif here answers as text only; changes go through the preview and confirm screens.
          </p>
        </div>
      </section>
    </div>
  );
}
