export function greeting(date = new Date()): string {
  const hour = date.getHours();
  if (hour < 5) return 'Still up';
  if (hour < 12) return 'Good morning';
  if (hour < 18) return 'Good afternoon';
  return 'Good evening';
}

export function shortTime(epochMs: number): string {
  if (!epochMs || epochMs < 1_000_000_000_000) return 'Unknown time';
  const date = new Date(epochMs);
  const now = new Date();
  const sameDay = date.toDateString() === now.toDateString();
  const time = date.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });
  if (sameDay) return `Today, ${time}`;
  return `${date.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })}, ${time}`;
}

export function relativeTime(epochMs: number): string {
  if (!epochMs || epochMs < 1_000_000_000_000) return '';
  const seconds = Math.max(0, Math.round((Date.now() - epochMs) / 1000));
  if (seconds < 45) return 'Just now';
  if (seconds < 3600) return `${Math.round(seconds / 60)} min ago`;
  if (seconds < 86400) return `${Math.round(seconds / 3600)} h ago`;
  if (seconds < 604800) return `${Math.round(seconds / 86400)} d ago`;
  return new Date(epochMs).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}

const KNOWN_APPS: Record<string, string> = {
  'com.netflix.ninja': 'Netflix',
  'com.spotify.tv.android': 'Spotify',
  'com.plexapp.android': 'Plex',
  'tv.twitch.android.app': 'Twitch',
  'com.google.android.youtube.tv': 'YouTube',
  'com.google.android.youtube': 'YouTube',
  'com.disney.disneyplus': 'Disney+',
  'com.hulu.livingroomplus': 'Hulu',
  'com.amazon.amazonvideo.livingroom': 'Prime Video',
  'com.apple.atve.androidtv.appletv': 'Apple TV',
  'com.google.android.videos': 'Google TV',
  'com.google.android.play.games': 'Play Games',
  'com.android.vending': 'Google Play Store',
  'com.android.settings': 'Settings',
};

const GENERIC_TAILS = new Set(['android', 'app', 'ninja', 'client', 'launcher', 'tv', 'plus']);

export function prettyPackage(packageName: string): string {
  const known = KNOWN_APPS[packageName];
  if (known) return known;
  const parts = packageName.split('.');
  let tail = parts.pop() ?? packageName;
  if (GENERIC_TAILS.has(tail.toLowerCase()) && parts.length > 0) {
    tail = parts.pop() ?? tail;
  }
  const cleaned = tail.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' ');
  return cleaned.charAt(0).toUpperCase() + cleaned.slice(1);
}

export function monogram(value: string): string {
  const cleaned = value.replace(/[^a-zA-Z0-9 ]/g, ' ');
  const words = cleaned.split(/\s+/).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  return (words[0]?.slice(0, 2) ?? '?').toUpperCase();
}

export function categoryLabel(category: string): string {
  const map: Record<string, string> = {
    manufacturer_content: 'Manufacturer',
    telemetry: 'Telemetry',
    background: 'Background',
    preloaded: 'Preloaded',
    ask_first: 'Ask first',
    home: 'Home',
    System: 'System',
    Protected: 'Protected',
    Unknown: 'Unknown',
  };
  return map[category] ?? category.replace(/_/g, ' ');
}

export function riskTone(risk: string): 'low' | 'medium' | 'high' | 'protected' {
  const value = risk.toLowerCase();
  if (value.includes('protected')) return 'protected';
  if (value.includes('high')) return 'high';
  if (value.includes('medium')) return 'medium';
  return 'low';
}

export function riskLabel(risk: string): string {
  const tone = riskTone(risk);
  if (tone === 'protected') return 'Protected';
  const word = risk.split(/\s+/)[0];
  return word ? word.charAt(0).toUpperCase() + word.slice(1).toLowerCase() : 'Unknown';
}

export function latencyLabel(capturedAt: number): string {
  if (!capturedAt) return 'Waiting';
  const seconds = Math.max(0, Math.round((Date.now() - capturedAt) / 1000));
  if (seconds <= 1) return 'Live';
  return `${seconds}s ago`;
}
