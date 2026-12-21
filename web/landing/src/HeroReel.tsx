import './hero-reel.css';
import { useEffect, useRef, useState } from 'react';
import { Icon } from '@/components/Icon';
import { cn } from '@/lib/utils';
import type { TvDesign } from './data/assets';

/*
 * The hero's motion demo: Meridian recorded straight from the TV's own video encoder with the
 * Remotif MCP's record_demo tool (scripted remote keys, no screen-mirror re-encode), then cut into
 * a seamless loop. It shows the console focus highlight, the play-once sheen and three detail
 * windows opening with the shatter, dolly and tilt transition: Conditions, Forecast and Tonight.
 */
const BASE = import.meta.env.BASE_URL;
const POSTER = `${BASE}video/meridian-hero-poster.jpg`;

export const MERIDIAN_REEL: TvDesign = {
  id: 'meridian',
  name: 'Meridian',
  note: 'in motion: focus, sheen and detail windows',
  swatch: '#5fe0c0',
  src: POSTER,
  srcSet: `${POSTER} 1280w`,
  alt: 'Remotif Meridian on a Sony BRAVIA, recorded from the TV: the remote moves a console-style highlight across slanted widget cards, opens the Conditions, Forecast and Tonight cards into detail windows that shatter in with a camera tilt, then browses the app row.',
};

export function HeroReel({ className }: { className?: string }) {
  const video = useRef<HTMLVideoElement | null>(null);
  const [paused, setPaused] = useState(false);
  const userPaused = useRef(false);

  useEffect(() => {
    const el = video.current;
    if (!el) return;
    const reduce = window.matchMedia('(prefers-reduced-motion: reduce)');
    if (reduce.matches) {
      userPaused.current = true;
      el.pause();
      setPaused(true);
    }
    // Only decode while the hero is on screen.
    const seen = new IntersectionObserver(
      ([entry]) => {
        if (userPaused.current) return;
        if (entry.isIntersecting) void el.play().catch(() => setPaused(true));
        else el.pause();
      },
      { threshold: 0.15 },
    );
    seen.observe(el);
    return () => seen.disconnect();
  }, []);

  const toggle = () => {
    const el = video.current;
    if (!el) return;
    if (el.paused) {
      userPaused.current = false;
      void el.play().then(() => setPaused(false), () => setPaused(true));
    } else {
      userPaused.current = true;
      el.pause();
      setPaused(true);
    }
  };

  return (
    <div className={cn('reel group relative', className)}>
      <video
        ref={video}
        className="aspect-video w-full object-cover"
        width={1280}
        height={720}
        poster={POSTER}
        autoPlay
        muted
        loop
        playsInline
        preload="auto"
        disablePictureInPicture
        aria-label={MERIDIAN_REEL.alt}
        onPlay={() => setPaused(false)}
        onPause={() => setPaused(true)}
      >
        <source src={`${BASE}video/meridian-hero.webm`} type='video/webm; codecs="av01.0.05M.08"' />
        <source src={`${BASE}video/meridian-hero.mp4`} type="video/mp4" />
      </video>
      <div className="reel-chip" aria-hidden="true">
        <span className="reel-dot" />
        Recorded on the TV
      </div>
      <button
        type="button"
        onClick={toggle}
        className="reel-toggle"
        aria-label={paused ? 'Play the Meridian demo' : 'Pause the Meridian demo'}
        aria-pressed={paused}
      >
        <Icon name={paused ? 'play' : 'pause'} size={15} />
      </button>
    </div>
  );
}
