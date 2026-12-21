import { useEffect, useRef, useState } from 'react';
import { Icon } from '../components/Icon';
import { Dpad, KeyButton } from '../components/Dpad';
import { EmptyState } from '../components/AsyncState';
import { Button } from '../components/ui/button';
import { useTv } from '../lib/store';
import type { RemoteKey, Screen } from '../lib/types';

const HOLD_MS = 900;

export function RemoteScreen({ onNavigate }: { onNavigate: (screen: Screen) => void }) {
  const { status, sendKey, scanTv } = useTv();
  const tv = status?.tv ?? null;
  const connected = Boolean(tv?.connected);
  const demo = status?.server.demo ?? false;
  const companion = status?.companion ?? null;
  const [flash, setFlash] = useState<RemoteKey | null>(null);
  const flashTimer = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (flashTimer.current) window.clearTimeout(flashTimer.current);
    },
    [],
  );

  const press = (key: RemoteKey) => {
    setFlash(key);
    if (flashTimer.current) window.clearTimeout(flashTimer.current);
    flashTimer.current = window.setTimeout(() => setFlash(null), 220);
    void sendKey(key);
  };

  if (!connected) {
    return (
      <div className="screen">
        <header className="page-head">
          <h1 className="screen-title">Remote</h1>
        </header>
        <EmptyState
          icon="remote"
          title="The TV is not connected"
          body="The bridge mirrors the TV selected in Remotif on the computer. Reconnect there, then check again."
          action={
            <Button type="button" variant="primary" onClick={() => void scanTv()}>
              <Icon name="refresh" size={17} />
              Check again
            </Button>
          }
        />
        <Button type="button" variant="secondary" className="w-full" onClick={() => onNavigate('settings')}>
          Connection settings
          <Icon name="chevron" size={16} />
        </Button>
      </div>
    );
  }

  return (
    <div className="screen screen-remote">
      <header className="page-head">
        <h1 className="screen-title">Remote</h1>
        <p className="sub">{tv?.name} · {demo ? 'simulated keys; no TV is contacted.' : 'keys go straight to the selected TV.'}</p>
      </header>

      <section className={`remote-plate ${flash ? `flash-${flash}` : ''}`}>
        <div className="remote-plate-head">
          <div>
            <p className="eyebrow">{demo ? 'Demo TV' : companion ? 'Paired directly' : 'Live TV'}</p>
            <strong>{tv?.name}</strong>
          </div>
          {companion ? (
            <span className="status-chip is-inline is-on">
              <i className="is-on" aria-hidden="true" />
              Revision {companion.revision}
            </span>
          ) : (
            <HoldPower onPower={() => press('power')} />
          )}
        </div>

        <Dpad onKey={press} size="full" />

        <div className="remote-row">
          <KeyButton icon="back" label="Back" onPress={() => press('back')} wide />
          <KeyButton icon="homeKey" label="Home" onPress={() => press('home')} wide />
          {companion ? (
            <KeyButton icon="menu" label="Recents" onPress={() => press('recents')} wide />
          ) : (
            <KeyButton icon="menu" label="Menu" onPress={() => press('menu')} wide />
          )}
        </div>
      </section>

      {companion ? (
        <section className="remote-section">
          <div className="section-label">
            <span>What this remote can do</span>
            <em>Honest limits</em>
          </div>
          <p className="remote-note">
            {'D-pad and OK move focus inside Remotif Home. Back, Home and Recents need Remotif '}
            {'turned on under Settings › Accessibility on the TV. Volume, playback, power and '}
            {'wake use the TV’s system keys, which a paired app cannot inject, so they stay in '}
            {'the desktop app. Apps launch from the Home screen.'}
          </p>
          <Button type="button" variant="secondary" className="w-full" onClick={() => onNavigate('home')}>
            Open apps on the TV
            <Icon name="chevron" size={16} />
          </Button>
        </section>
      ) : (
        <>
          <section className="remote-section">
            <div className="section-label">
              <span>Volume</span>
              <em>Mute keeps the level</em>
            </div>
            <div className="volume-rocker">
              <button type="button" className="rocker-key" aria-label="Volume down" onClick={() => press('volume_down')}>
                <Icon name="volumeDown" size={22} />
                <span>Down</span>
              </button>
              <button type="button" className="rocker-key is-mute" aria-label="Mute" onClick={() => press('mute')}>
                <Icon name="mute" size={21} />
                <span>Mute</span>
              </button>
              <button type="button" className="rocker-key" aria-label="Volume up" onClick={() => press('volume_up')}>
                <Icon name="volumeUp" size={22} />
                <span>Up</span>
              </button>
            </div>
          </section>

          <section className="remote-section">
            <div className="section-label">
              <span>Playback</span>
              <em>Works inside most players</em>
            </div>
            <div className="media-row">
              <KeyButton icon="rewind" label="Rewind" onPress={() => press('rewind')} wide />
              <button type="button" className="media-main" aria-label="Play or pause" onClick={() => press('play_pause')}>
                <Icon name="play" size={30} />
              </button>
              <KeyButton icon="forward" label="Fast forward" onPress={() => press('fast_forward')} wide />
            </div>
          </section>

          <button type="button" className="wake-button" onClick={() => press('wake')}>
            <Icon name="sun" size={18} />
            Wake the screen
          </button>

          <p className="remote-note">
            Power is a hold on purpose. Volume, mute and playback are reversible; power is not.
          </p>
        </>
      )}
    </div>
  );
}

function HoldPower({ onPower }: { onPower: () => void }) {
  const [holding, setHolding] = useState(false);
  const timer = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (timer.current) window.clearTimeout(timer.current);
    },
    [],
  );

  const cancel = () => {
    if (timer.current) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }
    setHolding(false);
  };

  const start = (event: React.PointerEvent) => {
    event.preventDefault();
    setHolding(true);
    timer.current = window.setTimeout(() => {
      timer.current = null;
      setHolding(false);
      onPower();
    }, HOLD_MS);
  };

  return (
    <button
      type="button"
      className={`power-hold ${holding ? 'is-holding' : ''}`}
      aria-label="Hold to send power to the TV"
      onPointerDown={start}
      onPointerUp={cancel}
      onPointerLeave={cancel}
      onPointerCancel={cancel}
      onContextMenu={(event) => event.preventDefault()}
    >
      <span className="power-ring" aria-hidden="true">
        <svg viewBox="0 0 44 44">
          <circle cx="22" cy="22" r="19" />
        </svg>
      </span>
      <Icon name="power" size={20} />
      <span>{holding ? 'Keep holding' : 'Power'}</span>
    </button>
  );
}
