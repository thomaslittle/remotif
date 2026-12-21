export type PlatformCode = 'D' | 'P' | 'T';

export const PLATFORM_LABEL: Record<PlatformCode, string> = {
  D: 'Desktop app',
  P: 'Phone via the desktop bridge',
  T: 'TV direct (preview)',
};

export const CAPABILITY_GROUPS: Array<{
  title: string;
  note: string;
  items: Array<{ label: string; platforms: PlatformCode[] }>;
}> = [
  {
    title: 'Make it yours',
    note: 'The whole Home document, not a skin.',
    items: [
      { label: 'Home layout', platforms: ['D', 'P'] },
      { label: 'Whole Home designs', platforms: ['D', 'P', 'T'] },
      { label: 'Designer', platforms: ['D', 'P'] },
      { label: 'Eighteen templates', platforms: ['D', 'P', 'T'] },
      { label: 'Home styles', platforms: ['D'] },
      { label: '23 font families', platforms: ['D', 'P'] },
      { label: 'Widgets and native cards', platforms: ['D', 'P'] },
      { label: 'Weather and usage panels', platforms: ['D'] },
      { label: 'Native shader backgrounds', platforms: ['D', 'T'] },
      { label: 'Launcher install and update', platforms: ['D'] },
      { label: 'Screensaver selection', platforms: ['D', 'P'] },
    ],
  },
  {
    title: 'Keep it clean',
    note: 'Reversible changes with a saved original.',
    items: [
      { label: 'Turn off optional apps', platforms: ['D', 'P'] },
      { label: 'Ads and tracking cleanup', platforms: ['D', 'P'] },
      { label: 'Private DNS', platforms: ['D', 'P'] },
      { label: 'Animation scales', platforms: ['D', 'P'] },
      { label: 'Cleanup presets', platforms: ['D', 'P'] },
      { label: 'Exact design and screensaver Undo', platforms: ['D', 'P', 'T'] },
      { label: 'Cleanup restore points', platforms: ['D', 'P'] },
      { label: 'App inventory', platforms: ['D', 'P'] },
      { label: 'APK review and install', platforms: ['D'] },
    ],
  },
  {
    title: 'Watch and control',
    note: 'The set, in real time or one key at a time.',
    items: [
      { label: 'Live view and H.264 mirroring', platforms: ['D'] },
      { label: 'Screenshots', platforms: ['D'] },
      { label: 'D-pad and OK', platforms: ['D', 'P', 'T'] },
      { label: 'Back, Home, Menu and Recents', platforms: ['D', 'P'] },
      { label: 'Volume, mute and playback', platforms: ['D', 'P'] },
      { label: 'Power and wake', platforms: ['D', 'P'] },
      { label: 'Health and storage', platforms: ['D', 'P'] },
      { label: 'Launch a TV app', platforms: ['D', 'P', 'T'] },
      { label: 'TV switcher', platforms: ['D'] },
      { label: 'Command palette', platforms: ['D'] },
      { label: 'Desktop shell themes', platforms: ['D'] },
    ],
  },
  {
    title: 'Ask and connect',
    note: 'A phone on your LAN, and an assistant that drafts.',
    items: [
      { label: 'Motif text threads', platforms: ['D', 'P'] },
      { label: 'Motif design drafting', platforms: ['D', 'P'] },
      { label: 'MCP and your own agent', platforms: ['D'] },
      { label: 'Phone bridge', platforms: ['D'] },
      { label: 'Pair and revoke a phone', platforms: ['D', 'P', 'T'] },
      { label: 'Designs, Home and routines on a phone', platforms: ['D', 'P'] },
      { label: 'TV direct companion', platforms: ['T'] },
      { label: 'Accessibility keys on the TV', platforms: ['T'] },
      { label: 'Backups and restore', platforms: ['D', 'P'] },
    ],
  },
];
