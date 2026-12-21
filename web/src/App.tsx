import { useCallback, useEffect, useRef, useState } from 'react';
import { TvProvider, useTv } from './lib/store';
import { useScreen } from './lib/router';
import { TabBar } from './components/TabBar';
import { ToastStack } from './components/ToastStack';
import { BrandMark } from './components/BrandMark';
import { AppChrome, RemoteSheet, Sidebar } from './components/AppChrome';
import { MotifDock } from './components/MotifDock';
import { ConnectScreen } from './screens/Connect';
import { HomeScreen } from './screens/Home';
import { RemoteScreen } from './screens/Remote';
import { CleanupScreen } from './screens/Cleanup';
import { LibraryScreen } from './screens/Library';
import { SettingsScreen } from './screens/Settings';
import { DesignsScreen } from './screens/Designs';
import { DesignEditorScreen } from './screens/DesignEditor';
import { HomeLayoutScreen } from './screens/HomeLayout';
import { RoutinesScreen } from './screens/Routines';
import { MotifScreen } from './screens/Motif';
import { MoreScreen } from './screens/More';
import type { Screen } from './lib/types';

export function App() {
  return (
    <TvProvider>
      <Root />
    </TvProvider>
  );
}

function Root() {
  const { phase, status } = useTv();
  const [screen, navigate] = useScreen();
  const [remoteOpen, setRemoteOpen] = useState(false);
  const [motifOpen, setMotifOpen] = useState(false);
  const main = useRef<HTMLElement | null>(null);

  const onConnected = useCallback(() => {
    navigate('home');
  }, [navigate]);

  useEffect(() => {
    main.current?.scrollTo({ top: 0, left: 0 });
  }, [screen]);

  useEffect(() => {
    setRemoteOpen(false);
  }, [screen]);

  // Ctrl+J / ⌘J opens the Motif design composer from any screen.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== 'j' || !(event.ctrlKey || event.metaKey)) return;
      if (!status?.capabilities.motif) return;
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) {
        return;
      }
      event.preventDefault();
      setMotifOpen((current) => !current);
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [status?.capabilities.motif]);

  if (phase === 'boot') return <Splash />;
  if (phase === 'connect')
    return (
      <>
        <ConnectScreen onConnected={onConnected} />
        {/* Connect validation reports through toasts; without the stack the
            person saw no feedback at all on the first-run screen. */}
        <ToastStack />
      </>
    );

  return (
    <div className="app">
      <Sidebar
        screen={screen}
        onNavigate={navigate}
        onOpenRemote={() => setRemoteOpen(true)}
        onOpenMotif={() => setMotifOpen(true)}
      />
      <AppChrome
        screen={screen}
        onNavigate={navigate}
        onOpenRemote={() => setRemoteOpen(true)}
        onOpenMotif={() => setMotifOpen(true)}
      />
      <main className="app-main" key={screen} ref={main}>
        {screen === 'home' && <HomeScreen onNavigate={navigate} />}
        {screen === 'remote' && <RemoteScreen onNavigate={navigate} />}
        {screen === 'cleanup' && <CleanupScreen />}
        {screen === 'library' && <LibraryScreen />}
        {screen === 'settings' && <SettingsScreen />}
        {screen === 'designs' && <DesignsScreen onNavigate={navigate} />}
        {screen === 'design-editor' && <DesignEditorScreen onNavigate={navigate} />}
        {screen === 'home-layout' && <HomeLayoutScreen />}
        {screen === 'routines' && <RoutinesScreen />}
        {screen === 'motif' && <MotifScreen onNavigate={navigate} />}
        {screen === 'more' && <MoreScreen onNavigate={navigate} />}
      </main>
      {screen !== 'design-editor' && <TabBar current={screen} onNavigate={navigate} />}
      <RemoteSheet open={remoteOpen} onClose={() => setRemoteOpen(false)} />
      <MotifDock open={motifOpen} onClose={() => setMotifOpen(false)} onNavigate={navigate} />
      <ToastStack />
    </div>
  );
}

function Splash() {
  return (
    <div className="splash">
      <div className="splash-inner">
        <BrandMark size={40} />
        <p className="splash-line">Reconnecting to your TV…</p>
        <span className="splash-bar" aria-hidden="true">
          <span />
        </span>
      </div>
    </div>
  );
}

export type { Screen };
