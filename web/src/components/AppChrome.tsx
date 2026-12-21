import { BrandMark } from './BrandMark';
import { Icon, type IconName } from './Icon';
import { MotifMark } from './MotifMark';
import { Sheet } from './Sheet';
import { Dpad, KeyButton } from './Dpad';
import { useTv } from '../lib/store';
import type { Screen } from '../lib/types';

const TITLES: Partial<Record<Screen, string>> = {
  home: 'Home',
  remote: 'Remote',
  motif: 'Motif',
  designs: 'Designs',
  'design-editor': 'Edit design',
  more: 'More',
  cleanup: 'Clean up',
  library: 'Health & apps',
  settings: 'Settings',
  'home-layout': 'Home layout',
  routines: 'Routines',
};

const BACK_TO_MORE: Screen[] = ['cleanup', 'library', 'settings', 'home-layout', 'routines'];
const TAB_SCREENS: Screen[] = ['home', 'remote', 'motif', 'designs', 'more'];

/** One status word for the whole app: demo, live over the bridge, TV direct, or offline. */
export function connectionLabel(
  status: ReturnType<typeof useTv>['status'],
  linkLost = false,
): {
  word: string;
  detail: string;
  tone: 'on' | 'demo' | 'off';
} {
  const demo = status?.server.demo ?? false;
  const connected = Boolean(status?.tv?.connected);
  const direct = Boolean(status?.companion);
  // A dead bridge cannot report anything about the TV, so say that instead of
  // keeping a stale Live/Demo word. The next successful poll clears it.
  if (linkLost) return { word: 'Offline', detail: 'no answer from the bridge', tone: 'off' };
  if (demo) return { word: 'Demo', detail: 'no TV is contacted', tone: 'demo' };
  if (!connected) return { word: 'Offline', detail: direct ? 'The TV is not answering' : 'No TV selected', tone: 'off' };
  return { word: 'Live', detail: direct ? 'Paired with the TV directly' : 'Through the desktop bridge', tone: 'on' };
}

export function AppChrome({
  screen,
  onNavigate,
  onOpenRemote,
  onOpenMotif,
}: {
  screen: Screen;
  onNavigate: (screen: Screen) => void;
  onOpenRemote: () => void;
  onOpenMotif: () => void;
}) {
  const { status, linkLost } = useTv();
  const state = connectionLabel(status, linkLost);
  const isTab = TAB_SCREENS.includes(screen);
  const back = screen === 'design-editor' ? 'designs' : BACK_TO_MORE.includes(screen) ? 'more' : null;

  return (
    <header className="app-chrome">
      <div className="app-chrome-inner">
        <div className="app-chrome-left">
          {back ? (
            <button
              type="button"
              className="chrome-back-link"
              onClick={() => onNavigate(back)}
              aria-label={`Back to ${TITLES[back] ?? 'previous'}`}
            >
              <Icon name="arrowLeft" size={20} />
              <span>{TITLES[back]}</span>
            </button>
          ) : (
            <span className={`chrome-brand ${isTab ? '' : 'is-hidden'}`}>
              <BrandMark size={22} />
            </span>
          )}
        </div>
        <div className="app-chrome-right">
          <button
            type="button"
            className={`chrome-status is-${state.tone}`}
            onClick={() => onNavigate('settings')}
            aria-label={`${state.word}: ${status?.tv?.name ?? ''} ${state.detail}. Open connection settings`}
          >
            <i aria-hidden="true" />
            <span>{state.word}</span>
          </button>
          <button
            type="button"
            className="chrome-icon"
            onClick={onOpenMotif}
            aria-label="Open Motif design composer"
            title="Motif · Ctrl+J"
            hidden={!status?.capabilities.motif}
          >
            <MotifMark size={20} />
          </button>
          <button
            type="button"
            className="chrome-icon"
            onClick={onOpenRemote}
            aria-label="Open remote control"
            title="Remote"
          >
            <Icon name="remote" size={20} />
          </button>
        </div>
      </div>
    </header>
  );
}

/** Desktop-width navigation (≥1024px). Phones use the top chrome and the tab bar instead. */
export function Sidebar({
  screen,
  onNavigate,
  onOpenRemote,
  onOpenMotif,
}: {
  screen: Screen;
  onNavigate: (screen: Screen) => void;
  onOpenRemote: () => void;
  onOpenMotif: () => void;
}) {
  const { status, linkLost } = useTv();
  const caps = status?.capabilities;
  const state = connectionLabel(status, linkLost);
  const direct = Boolean(status?.companion);
  const primary: Array<{ screen: Screen; label: string; icon: IconName | 'motif'; owns: Screen[]; show: boolean }> = [
    { screen: 'home', label: 'Home', icon: 'home', owns: ['home'], show: true },
    { screen: 'designs', label: 'Designs', icon: 'palette', owns: ['designs', 'design-editor'], show: true },
    { screen: 'remote', label: 'Remote', icon: 'remote', owns: ['remote'], show: true },
    { screen: 'motif', label: 'Motif', icon: 'motif', owns: ['motif'], show: Boolean(caps?.motif) },
  ];
  const tools: Array<{ screen: Screen; label: string; icon: IconName; show: boolean }> = [
    { screen: 'home-layout', label: 'Home layout', icon: 'layers', show: Boolean(caps?.home) },
    { screen: 'routines', label: 'Routines', icon: 'bolt', show: Boolean(caps?.routines) },
    { screen: 'cleanup', label: 'Clean up', icon: 'sparkle', show: Boolean(caps?.cleanup) },
    { screen: 'library', label: 'Health & apps', icon: 'library', show: true },
  ];

  const item = (entry: { screen: Screen; label: string; icon: IconName | 'motif'; owns?: Screen[] }) => {
    const active = (entry.owns ?? [entry.screen]).includes(screen);
    return (
      <button
        key={entry.screen}
        type="button"
        className={`side-item ${active ? 'is-active' : ''}`}
        aria-current={active ? 'page' : undefined}
        onClick={() => onNavigate(entry.screen)}
      >
        {entry.icon === 'motif' ? <MotifMark size={18} /> : <Icon name={entry.icon} size={18} />}
        <span>{entry.label}</span>
      </button>
    );
  };

  return (
    <aside className="sidebar" aria-label="Remotif">
      <div className="sidebar-brand">
        <BrandMark size={24} />
      </div>
      <button
        type="button"
        className={`side-tv is-${state.tone}`}
        onClick={() => onNavigate('settings')}
        aria-label="Connection settings"
      >
        <span className="side-tv-name">{status?.tv?.name ?? 'No TV selected'}</span>
        <span className="side-tv-state">
          <i aria-hidden="true" />
          {state.word} · {state.detail}
        </span>
      </button>
      <nav className="side-nav" aria-label="Screens">
        {primary.filter((entry) => entry.show).map(item)}
        <p className="side-group">On this TV</p>
        {tools.filter((entry) => entry.show).map(item)}
        {direct && (
          <p className="side-note">
            Home layout, routines, clean up and Motif need the desktop bridge.
          </p>
        )}
      </nav>
      <div className="side-foot side-actions">
        <button type="button" className="side-item" onClick={onOpenRemote}>
          <Icon name="remote" size={18} />
          <span>Quick remote</span>
        </button>
        {caps?.motif && (
          <button type="button" className="side-item" onClick={onOpenMotif} title="Ctrl+J">
            <MotifMark size={18} />
            <span>Draft with Motif</span>
            <kbd className="side-kbd">Ctrl J</kbd>
          </button>
        )}
        {item({ screen: 'settings', label: 'Settings', icon: 'settings' })}
      </div>
    </aside>
  );
}

export function RemoteSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { status, sendKey, toast } = useTv();
  const connected = Boolean(status?.tv?.connected);
  const demo = status?.server.demo ?? false;
  const companion = status?.companion ?? null;

  const press = (key: Parameters<typeof sendKey>[0]) => {
    if (!connected) {
      toast('Connect the TV in Remotif first.', 'info');
      return;
    }
    void sendKey(key);
  };

  return (
    <Sheet
      open={open}
      onClose={onClose}
      title="Remote"
      subtitle={
        demo
          ? 'Demo TV · simulated'
          : connected
            ? status?.tv?.name ?? 'Your TV'
            : 'No TV connected'
      }
      className="sheet-remote"
    >
      <div className="remote-sheet">
        <div className="remote-sheet-pad">
          <Dpad size="compact" onKey={press} disabled={!connected} />
        </div>
        <div className="remote-sheet-actions">
          <div className="remote-row is-three">
            <KeyButton icon="back" label="Back" onPress={() => press('back')} disabled={!connected} subtle />
            <KeyButton icon="homeKey" label="Home" onPress={() => press('home')} disabled={!connected} subtle />
            {companion ? (
              <KeyButton icon="menu" label="Recents" onPress={() => press('recents')} disabled={!connected} subtle />
            ) : (
              <KeyButton icon="menu" label="Menu" onPress={() => press('menu')} disabled={!connected} subtle />
            )}
          </div>
          {!companion && (
            <>
              <div className="remote-row is-three">
                <KeyButton icon="volumeUp" label="Volume up" onPress={() => press('volume_up')} disabled={!connected} subtle />
                <KeyButton icon="mute" label="Mute" onPress={() => press('mute')} disabled={!connected} subtle />
                <KeyButton icon="volumeDown" label="Volume down" onPress={() => press('volume_down')} disabled={!connected} subtle />
              </div>
              <div className="remote-row is-three">
                <KeyButton icon="rewind" label="Rewind" onPress={() => press('rewind')} disabled={!connected} subtle />
                <KeyButton icon="play" label="Play or pause" onPress={() => press('play_pause')} disabled={!connected} subtle />
                <KeyButton icon="forward" label="Fast forward" onPress={() => press('fast_forward')} disabled={!connected} subtle />
              </div>
            </>
          )}
          {companion && (
            <p className="settings-note">
              D-pad works inside Remotif Home. Back, Home and Recents need the TV's accessibility
              service. Volume and playback stay on the TV remote or the desktop bridge.
            </p>
          )}
        </div>
      </div>
    </Sheet>
  );
}
