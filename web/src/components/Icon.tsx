import type { ReactNode, SVGProps } from 'react';

export type IconName =
  | 'home'
  | 'remote'
  | 'sparkle'
  | 'library'
  | 'settings'
  | 'chevron'
  | 'arrowLeft'
  | 'arrowUpRight'
  | 'power'
  | 'back'
  | 'homeKey'
  | 'menu'
  | 'volumeUp'
  | 'volumeDown'
  | 'mute'
  | 'play'
  | 'pause'
  | 'rewind'
  | 'forward'
  | 'lock'
  | 'check'
  | 'refresh'
  | 'copy'
  | 'link'
  | 'search'
  | 'x'
  | 'wifi'
  | 'shield'
  | 'clock'
  | 'apps'
  | 'tv'
  | 'undo'
  | 'alert'
  | 'sun'
  | 'moon'
  | 'system'
  | 'qr'
  | 'bolt'
  | 'palette'
  | 'pencil'
  | 'dots'
  | 'phone'
  | 'layers'
  | 'eye';

const paths: Record<IconName, ReactNode> = {
  home: (
    <>
      <path d="M3.5 10.5 12 3l8.5 7.5" />
      <path d="M5.5 9.5V20h13V9.5" />
      <path d="M9.5 20v-5.5h5V20" />
    </>
  ),
  remote: (
    <>
      <rect x="7" y="2.5" width="10" height="19" rx="3.2" />
      <circle cx="12" cy="7" r="1.6" />
      <path d="M9.5 12h5M9.5 15h5M9.5 18h5" />
    </>
  ),
  sparkle: (
    <>
      <path d="M12 2.8c.7 4.4 2.2 5.9 6.6 6.6-4.4.7-5.9 2.2-6.6 6.6-.7-4.4-2.2-5.9-6.6-6.6 4.4-.7 5.9-2.2 6.6-6.6Z" />
      <path d="M5 15.5c.35 2.2 1.1 2.95 3.3 3.3-2.2.35-2.95 1.1-3.3 3.3-.35-2.2-1.1-2.95-3.3-3.3 2.2-.35 2.95-1.1 3.3-3.3Z" />
    </>
  ),
  library: (
    <>
      <rect x="3.5" y="4" width="4" height="16" rx="1.2" />
      <rect x="10" y="4" width="4" height="16" rx="1.2" />
      <path d="m17 5.2 3.2 14.4" />
    </>
  ),
  settings: (
    <>
      <path d="M4 7h7M15 7h5M4 17h4M12 17h8" />
      <circle cx="13" cy="7" r="2.2" />
      <circle cx="10" cy="17" r="2.2" />
    </>
  ),
  chevron: <path d="m9 5.5 6.5 6.5L9 18.5" />,
  arrowLeft: <path d="M15.5 5 9 12l6.5 7" />,
  arrowUpRight: (
    <>
      <path d="M7 17 17 7" />
      <path d="M9 7h8v8" />
    </>
  ),
  power: (
    <>
      <path d="M12 3v8" />
      <path d="M7.2 5.9a8 8 0 1 0 9.6 0" />
    </>
  ),
  back: (
    <>
      <path d="M8.5 13.5 4 9l4.5-4.5" />
      <path d="M4 9h9a6 6 0 0 1 0 12H8" />
    </>
  ),
  homeKey: (
    <>
      <path d="M3.5 11 12 4l8.5 7" />
      <path d="M6 9.8V20h12V9.8" />
    </>
  ),
  menu: <path d="M4 7h16M4 12h16M4 17h10" />,
  volumeUp: (
    <>
      <path d="M4 9.5h3.5L12 5.5v13L7.5 14.5H4Z" />
      <path d="M16 9a4 4 0 0 1 0 6M18.5 6.5a7.5 7.5 0 0 1 0 11" />
    </>
  ),
  volumeDown: (
    <>
      <path d="M4 9.5h3.5L12 5.5v13L7.5 14.5H4Z" />
      <path d="M16 9a4 4 0 0 1 0 6" />
    </>
  ),
  mute: (
    <>
      <path d="M4 9.5h3.5L12 5.5v13L7.5 14.5H4Z" />
      <path d="m16 9.5 5 5m0-5-5 5" />
    </>
  ),
  play: <path d="M8 5.5v13l10-6.5Z" />,
  pause: (
    <>
      <path d="M8 5.5v13M16 5.5v13" />
    </>
  ),
  rewind: (
    <>
      <path d="M11.5 6v12L4 12Z" />
      <path d="M20 6v12l-7.5-6Z" />
    </>
  ),
  forward: (
    <>
      <path d="M12.5 6v12L20 12Z" />
      <path d="M4 6v12l7.5-6Z" />
    </>
  ),
  lock: (
    <>
      <rect x="4.5" y="10" width="15" height="10.5" rx="2.5" />
      <path d="M8 10V7.5a4 4 0 0 1 8 0V10" />
    </>
  ),
  check: <path d="m4.5 12.5 5 5 10-11" />,
  refresh: (
    <>
      <path d="M20 12a8 8 0 1 1-2.3-5.6" />
      <path d="M20 4v5h-5" />
    </>
  ),
  copy: (
    <>
      <rect x="8" y="8" width="12" height="12" rx="2.5" />
      <path d="M16 8V6.5A2.5 2.5 0 0 0 13.5 4h-7A2.5 2.5 0 0 0 4 6.5v7A2.5 2.5 0 0 0 6.5 16H8" />
    </>
  ),
  link: (
    <>
      <path d="M10 13.5a4.5 4.5 0 0 0 6.4 0l2.6-2.6a4.5 4.5 0 0 0-6.4-6.4L11.3 5.8" />
      <path d="M14 10.5a4.5 4.5 0 0 0-6.4 0l-2.6 2.6a4.5 4.5 0 0 0 6.4 6.4l1.3-1.3" />
    </>
  ),
  search: (
    <>
      <circle cx="10.5" cy="10.5" r="6.5" />
      <path d="m15.5 15.5 4.5 4.5" />
    </>
  ),
  x: <path d="M6 6l12 12M18 6 6 18" />,
  wifi: (
    <>
      <path d="M3 9a13 13 0 0 1 18 0" />
      <path d="M6 12.5a9 9 0 0 1 12 0" />
      <path d="M9 16a4.5 4.5 0 0 1 6 0" />
      <circle cx="12" cy="19" r=".7" fill="currentColor" />
    </>
  ),
  shield: (
    <>
      <path d="M12 3 5 6v5.5c0 4.2 2.8 7.7 7 9.5 4.2-1.8 7-5.3 7-9.5V6Z" />
      <path d="m9 12 2.2 2.2L15.5 10" />
    </>
  ),
  clock: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7v5.3l3.5 2" />
    </>
  ),
  apps: (
    <>
      <rect x="3.5" y="3.5" width="7" height="7" rx="2" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="2" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="2" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="2" />
    </>
  ),
  tv: (
    <>
      <rect x="3" y="5" width="18" height="12" rx="2.5" />
      <path d="M9 21h6M12 17v4" />
    </>
  ),
  undo: (
    <>
      <path d="M8 6 3.5 10.5 8 15" />
      <path d="M3.5 10.5h9a7 7 0 0 1 0 14h-2" />
    </>
  ),
  alert: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5V13M12 16.5v.2" />
    </>
  ),
  sun: (
    <>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M19.1 4.9l-1.8 1.8M6.7 17.3l-1.8 1.8" />
    </>
  ),
  moon: <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z" />,
  system: (
    <>
      <rect x="3" y="4" width="18" height="12.5" rx="2" />
      <path d="M8.5 20h7M12 16.5V20" />
    </>
  ),
  qr: (
    <>
      <rect x="3.5" y="3.5" width="6" height="6" rx="1" />
      <rect x="14.5" y="3.5" width="6" height="6" rx="1" />
      <rect x="3.5" y="14.5" width="6" height="6" rx="1" />
      <path d="M14.5 14.5h2.5v2.5h-2.5zM18 18h2.5v2.5H18zM14.5 20.5H17M20.5 14.5V17" />
    </>
  ),
  bolt: <path d="M13.5 2.5 5 13.5h6L10.5 21.5 19 10.5h-6Z" />,
  palette: (
    <>
      <path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.3 0 2-.8 2-1.8 0-1.4-1.3-1.6-1.3-2.9 0-1 .8-1.8 1.8-1.8h2.3a3.7 3.7 0 0 0 3.7-3.7C20.5 6.6 16.7 3.5 12 3.5Z" />
      <circle cx="7.8" cy="11" r="1.1" />
      <circle cx="10.5" cy="7.3" r="1.1" />
      <circle cx="15" cy="7.6" r="1.1" />
    </>
  ),
  pencil: (
    <>
      <path d="M4 20h4L19.2 8.8a2.3 2.3 0 0 0-3.2-3.2L4.8 16.8 4 20Z" />
      <path d="m14.5 7 2.5 2.5" />
    </>
  ),
  dots: (
    <>
      <circle cx="5.5" cy="12" r="1.2" />
      <circle cx="12" cy="12" r="1.2" />
      <circle cx="18.5" cy="12" r="1.2" />
    </>
  ),
  phone: (
    <>
      <rect x="6.5" y="2.5" width="11" height="19" rx="2.6" />
      <path d="M10.5 18.5h3" />
    </>
  ),
  layers: (
    <>
      <path d="m12 3.5 8.5 4.5-8.5 4.5L3.5 8 12 3.5Z" />
      <path d="m3.5 12 8.5 4.5 8.5-4.5M3.5 16l8.5 4.5 8.5-4.5" />
    </>
  ),
  eye: (
    <>
      <path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12Z" />
      <circle cx="12" cy="12" r="3" />
    </>
  ),
};

interface IconProps extends Omit<SVGProps<SVGSVGElement>, 'name'> {
  name: IconName;
  size?: number;
}

export function Icon({ name, size = 22, strokeWidth = 1.7, ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      {paths[name]}
    </svg>
  );
}
