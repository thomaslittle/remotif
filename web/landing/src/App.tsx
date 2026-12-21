import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Tabs, TabsList, TabsTrigger, TabsContent } from '@/components/ui/tabs';
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group';
import { Icon, type IconName } from '@/components/Icon';
import { MotifMark } from '@/components/MotifMark';
import { cn } from '@/lib/utils';
import { useCrossfade, useReveal, useScrolled, useWordReveal } from './lib/hooks';
import { DESKTOP, DESKTOP_LIVE, LAYERS, MOTIF_TV, PHONE_LIVE, SKY, TV, TV_DESIGNS, type Shot } from './data/assets';
import { HeroReel, MERIDIAN_REEL } from './HeroReel';
import { CAPABILITY_GROUPS, PLATFORM_LABEL, type PlatformCode } from './data/features';

/*
 * One offer (make the TV's Home your own), one audience (people with an Android TV or Google TV
 * they control), one primary action (set up your TV). Every product image is a real capture;
 * captions say whether it came from a real TV, the desktop demo profile or phone demo data, and
 * whether a TV state was a preview (night or rain shown on demand) rather than live weather.
 *
 * Art direction: ambient light. The TV is the light source; its picture spills colour onto the
 * wall behind it, and the rest of the page is a warm, dark room.
 */

const NAV = [
  { href: '#how', label: 'How it works' },
  { href: '#designs', label: 'Designs' },
  { href: '#phone', label: 'Phone' },
  { href: '#setup', label: 'Setup' },
  { href: '#faq', label: 'FAQ' },
];

const PRIMARY_CTA = 'Set up your TV';

const EASE = 'ease-[cubic-bezier(0.32,0.72,0,1)]';

type Vars = React.CSSProperties & Record<`--${string}`, string | number>;

function Brand() {
  return (
    <a href="#top" className="inline-flex items-center gap-2 rounded-full" aria-label="Remotif, back to top">
      <img src={import.meta.env.BASE_URL + "icons/mark.svg"} alt="" width={24} height={24} />
      <span className="text-lg font-semibold tracking-tight text-ink">Remotif</span>
    </a>
  );
}

/** A real capture, served as WebP with a JPEG fallback. */
function Capture({
  image,
  sizes,
  className,
  priority = false,
}: {
  image: Shot & { srcSet: string };
  sizes: string;
  className?: string;
  priority?: boolean;
}) {
  return (
    <picture>
      <source type="image/webp" srcSet={image.srcSet} sizes={sizes} />
      <img
        src={image.fallback}
        alt={image.alt}
        width={image.width}
        height={image.height}
        loading={priority ? 'eager' : 'lazy'}
        decoding="async"
        fetchPriority={priority ? 'high' : undefined}
        className={cn('h-auto w-full', className)}
      />
    </picture>
  );
}

/** Where an image came from, always stated next to it. */
function Source({ kind, children }: { kind: 'tv' | 'demo' | 'phone-demo'; children: React.ReactNode }) {
  return (
    <span className="inline-flex items-center gap-2 text-xs text-ink-muted">
      <span
        className={cn(
          'size-2 shrink-0 rounded-full',
          kind === 'tv' && 'bg-sage',
          kind !== 'tv' && 'border border-dashed border-amber',
        )}
        aria-hidden="true"
      />
      {children}
    </span>
  );
}

function SectionHead({
  eyebrow,
  title,
  lede,
  id,
  className,
}: {
  eyebrow: React.ReactNode;
  title: React.ReactNode;
  lede?: React.ReactNode;
  id?: string;
  className?: string;
}) {
  return (
    <div className={cn('grid gap-6 lg:grid-cols-12 lg:items-end lg:gap-12', className)} data-reveal>
      <div className="lg:col-span-7">
        <p className="eyebrow">{eyebrow}</p>
        <h2 id={id} className="h2 mt-5 max-w-[720px]">
          {title}
        </h2>
      </div>
      {lede && <p className="lede max-w-[460px] lg:col-span-5 lg:justify-self-end">{lede}</p>}
    </div>
  );
}

function Header({ scrolled }: { scrolled: boolean }) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement | null>(null);
  const panel = useRef<HTMLDivElement | null>(null);
  const [active, setActive] = useState<string>('');

  useEffect(() => {
    const sections = NAV.map((item) => document.querySelector<HTMLElement>(item.href)).filter(
      (node): node is HTMLElement => Boolean(node),
    );
    if (!('IntersectionObserver' in window) || !sections.length) return;
    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) setActive(`#${entry.target.id}`);
        });
      },
      { rootMargin: '-45% 0px -50% 0px' },
    );
    sections.forEach((node) => observer.observe(node));
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!open) return;
    const first = panel.current?.querySelector<HTMLAnchorElement>('a');
    first?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        setOpen(false);
        trigger.current?.focus();
      }
      if (event.key !== 'Tab' || !panel.current) return;
      const focusable = [trigger.current, ...Array.from(panel.current.querySelectorAll<HTMLElement>('a, button'))].filter(
        (node): node is HTMLElement => Boolean(node),
      );
      const firstNode = focusable[0];
      const lastNode = focusable[focusable.length - 1];
      if (event.shiftKey && document.activeElement === firstNode) {
        event.preventDefault();
        lastNode.focus();
      } else if (!event.shiftKey && document.activeElement === lastNode) {
        event.preventDefault();
        firstNode.focus();
      }
    };
    document.addEventListener('keydown', onKey);
    document.body.classList.add('overflow-hidden');
    return () => {
      document.removeEventListener('keydown', onKey);
      document.body.classList.remove('overflow-hidden');
    };
  }, [open]);

  return (
    <header className="pointer-events-none fixed inset-x-0 top-0 z-50 px-3 pt-3 md:pt-5">
      <div
        className={cn(
          'pointer-events-auto relative z-10 mx-auto flex w-full max-w-[1240px] items-center justify-between gap-4 rounded-full border py-2 pl-5 pr-2 transition-[background-color,border-color,box-shadow,max-width] duration-700',
          EASE,
          scrolled || open
            ? 'max-w-[1080px] border-line-strong bg-surface/70 shadow-[0_20px_50px_-30px_rgb(0_0_0/0.9)] backdrop-blur-xl backdrop-saturate-150'
            : 'border-transparent bg-transparent',
        )}
      >
        <div className="flex items-center gap-3">
          <Brand />
          <span className="hidden rounded-full border border-line px-2 py-0.5 text-[11px] font-medium text-ink-muted sm:inline">Preview</span>
        </div>
        <nav className="hidden items-center gap-1 lg:flex" aria-label="Primary">
          {NAV.map((item) => (
            <a
              key={item.href}
              href={item.href}
              aria-current={active === item.href ? 'true' : undefined}
              className="rounded-full px-3.5 py-2 text-sm text-ink-muted transition-colors hover:text-ink aria-[current=true]:bg-surface-3/70 aria-[current=true]:text-ink"
            >
              {item.label}
            </a>
          ))}
        </nav>
        <div className="flex items-center gap-2">
          <Button asChild variant="primary" size="sm" className="hidden rounded-full px-4 font-semibold sm:inline-flex">
            <a href="#setup">{PRIMARY_CTA}</a>
          </Button>
          <button
            ref={trigger}
            type="button"
            className="relative inline-flex size-11 items-center justify-center rounded-full border border-line text-ink lg:hidden"
            aria-label={open ? 'Close menu' : 'Open menu'}
            aria-expanded={open}
            aria-controls="site-menu"
            onClick={() => setOpen((value) => !value)}
          >
            <span
              className={cn(
                'absolute h-0.5 w-4 rounded-full bg-current transition-transform duration-500',
                EASE,
                open ? 'rotate-45' : '-translate-y-1',
              )}
            />
            <span
              className={cn(
                'absolute h-0.5 w-4 rounded-full bg-current transition-transform duration-500',
                EASE,
                open ? '-rotate-45' : 'translate-y-1',
              )}
            />
          </button>
        </div>
      </div>
      <div
        ref={panel}
        id="site-menu"
        className={cn(
          'pointer-events-auto fixed inset-0 z-0 overflow-y-auto bg-background/95 px-6 pb-12 pt-24 backdrop-blur-3xl transition-opacity duration-500 lg:hidden',
          EASE,
          open ? 'opacity-100' : 'pointer-events-none invisible opacity-0',
        )}
        aria-hidden={!open}
      >
        <nav className="mx-auto flex max-w-[520px] flex-col" aria-label="Mobile">
          {NAV.map((item, index) => (
            <a
              key={item.href}
              href={item.href}
              tabIndex={open ? 0 : -1}
              onClick={() => setOpen(false)}
              style={{ transitionDelay: open ? `${100 + index * 50}ms` : '0ms' }}
              className={cn(
                'border-b border-line py-4 text-4xl font-semibold tracking-tight text-ink transition-[transform,opacity] duration-700',
                EASE,
                open ? 'translate-y-0 opacity-100' : 'translate-y-12 opacity-0',
              )}
            >
              {item.label}
            </a>
          ))}
          <Button asChild variant="primary" className="mt-8 w-full rounded-full font-semibold">
            <a href="#setup" tabIndex={open ? 0 : -1} onClick={() => setOpen(false)}>
              {PRIMARY_CTA}
              <Icon name="chevron" size={16} className="rotate-90" />
            </a>
          </Button>
          <p className="mt-4 text-xs text-ink-muted">
            Unsigned desktop preview. Real TV testing so far on one Sony BRAVIA.
          </p>
        </nav>
      </div>
    </header>
  );
}

/* Signature's night and rain states live in the Live sky section; the hero shows distinct designs. */
/* Meridian's motion demo leads; the stills follow. */
const HERO_DESIGNS = [MERIDIAN_REEL, ...TV_DESIGNS.filter((item) => item.id !== 'signature-night' && item.id !== 'signature-rain')];
const HERO_SIZES = '(max-width: 1280px) 100vw, 1240px';

function Hero() {
  const { selected, shown: design, select } = useCrossfade(HERO_DESIGNS, HERO_SIZES);

  return (
    <section id="top" className="relative isolate pt-32 md:pt-44">
      <div className="hero-light" aria-hidden="true" />
      <div className="hero-grid" aria-hidden="true" />
      <div className="site-container">
        <div className="mx-auto max-w-[960px] text-center">
          <p
            className="rise inline-flex items-center gap-2 rounded-full border border-line bg-surface/60 py-1.5 pl-2.5 pr-3.5 text-sm text-ink-soft backdrop-blur"
            style={{ '--d': '0ms' } as Vars}
          >
            <span className="size-1.5 rounded-full bg-amber shadow-[0_0_10px_var(--amber)]" aria-hidden="true" />
            For Android TV and Google TV
          </p>
          <h1 className="rise display mt-7 text-[clamp(3rem,1rem+7.6vw,7.25rem)]" style={{ '--d': '90ms' } as Vars}>
            <span className="ink-text">Your TV’s Home,</span>
            <br />
            <span className="warm-text pr-[0.04em]">designed by you.</span>
          </h1>
          <p className="rise lede mx-auto mt-7 max-w-[600px]" style={{ '--d': '180ms' } as Vars}>
            Remotif swaps the stock Home screen for one you compose: your type, your colours, the apps you actually
            open. Preview it for your TV, apply it, and undo it exactly.
          </p>
          <div className="rise mt-9 flex flex-wrap items-center justify-center gap-3" style={{ '--d': '260ms' } as Vars}>
            <Button asChild variant="primary" size="lg" className="rounded-full px-7 text-base font-semibold">
              <a href="https://github.com/thomaslittle/remotif/releases/download/v0.1.0-preview.20261220/Remotif-0.1.0-preview.20261220-windows-x64.zip">
                Download for Windows
                <Icon name="chevron" size={18} className="rotate-90" />
              </a>
            </Button>
            <Button asChild variant="ghost" size="lg" className="rounded-full px-6 text-base text-ink-soft hover:text-ink">
              <a href="#inside">
                See inside the screen
                <Icon name="layers" size={18} />
              </a>
            </Button>
          </div>
          <p className="rise mt-5 text-sm text-ink-muted" style={{ '--d': '320ms' } as Vars}>
            Windows x64 · Unsigned portable preview · No root required
          </p>
        </div>

        <div className="relative mt-16 md:mt-24">
          <div className="ambient hero-ambient" style={{ backgroundImage: `url(${design.src})` }} aria-hidden="true" />
          <figure className="tv-settle">
            <div className="tv-power">
              <div className="shot hero-screen rounded-[22px] md:rounded-[28px]">
                {design.id === MERIDIAN_REEL.id ? (
                  <HeroReel />
                ) : (
                  <img
                    src={design.src}
                    srcSet={design.srcSet}
                    sizes={HERO_SIZES}
                    width={1600}
                    height={900}
                    alt={design.alt}
                    fetchPriority="high"
                    className="aspect-video w-full object-cover"
                  />
                )}
              </div>
            </div>
            <figcaption className="sr-only">
              {design.name}, a real capture from a Sony BRAVIA 4K VH2.
            </figcaption>
          </figure>
        </div>

        <div className="rise mt-10 grid gap-5" style={{ '--d': '900ms' } as Vars}>
          <ToggleGroup
            type="single"
            value={selected}
            onValueChange={(value) => value && select(value)}
            className="channels -mx-5 flex-nowrap justify-start gap-3 overflow-x-auto px-5 pb-1 pt-1 md:mx-0 md:justify-center md:px-0"
            aria-label="Show a design on the TV"
          >
            {HERO_DESIGNS.map((item) => (
              <ToggleGroupItem
                key={item.id}
                value={item.id}
                className="channel group w-[112px] shrink-0 flex-col items-stretch gap-2.5 rounded-xl text-left md:w-[128px]"
              >
                <span className="channel-thumb block aspect-video">
                  <img src={item.src} srcSet={item.srcSet} sizes="128px" alt="" loading="lazy" decoding="async" className="size-full object-cover" />
                </span>
                <span className="flex items-center gap-1.5 truncate text-xs text-ink-muted transition-colors group-hover:text-ink-soft group-data-[state=on]:text-ink">
                  <span className="size-1.5 shrink-0 rounded-full" style={{ backgroundColor: item.swatch }} aria-hidden="true" />
                  {item.name}
                </span>
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          <p className="text-center">
            <Source kind="tv">
              {design.name} · {design.note} · real capture{design.preview ? ` (${design.preview})` : ''}, Sony BRAVIA 4K VH2
            </Source>
          </p>
        </div>
      </div>
    </section>
  );
}

const MANIFESTO = 'The screen you see most should not feel like a billboard.';

const BENEFITS: Array<{ icon: IconName; title: string; body: string }> = [
  {
    icon: 'palette',
    title: 'A Home that looks like your room',
    body: 'Twenty-one templates to start from, real cities under the live weather, 23 bundled font families and your apps in the dock. One document covers the Home and the screensaver.',
  },
  {
    icon: 'eye',
    title: 'See it before the TV does',
    body: 'Each design is checked against the selected TV and previewed first. Nothing is written until you confirm.',
  },
  {
    icon: 'undo',
    title: 'An exact way back',
    body: 'Apply saves the previous design, its settings value and the screensaver. Undo writes them back and verifies them on the TV.',
  },
  {
    icon: 'shield',
    title: 'Stays in your home',
    body: 'Pair the phone locally without an account. The desktop, the phone and the TV talk over your own network.',
  },
];

function Manifesto() {
  const ref = useWordReveal<HTMLHeadingElement>();
  const words = MANIFESTO.split(' ');
  return (
    <section className="section" aria-labelledby="why-title">
      <div className="site-container">
        <h2 id="why-title" ref={ref} className="tagline display max-w-[1080px] text-[clamp(2.5rem,1.1rem+4.8vw,5.75rem)]">
          {words.map((word, index) => (
            <span
              key={`${word}-${index}`}
              className={cn('tagline-word', index === words.length - 1 && 'is-accent')}
              style={{ '--word-delay': `${(index % 6) * 50}ms` } as Vars}
            >
              {word}
              {index < words.length - 1 ? ' ' : ''}
            </span>
          ))}
        </h2>
        <div className="mt-16 grid gap-10 lg:grid-cols-12 lg:gap-12">
          <p className="lede max-w-[420px] lg:col-span-4" data-reveal>
            A TV’s Home is usually arranged around what someone else wants you to watch. Remotif gives that space back
            to you, with the care you would give any other room.
          </p>
          <ul className="grid gap-px overflow-hidden rounded-[26px] border border-line bg-line sm:grid-cols-2 lg:col-span-8" data-reveal>
            {BENEFITS.map((item) => (
              <li key={item.title} className="group bg-background p-7 transition-colors duration-500 hover:bg-surface md:p-8">
                <span className="inline-flex size-11 items-center justify-center rounded-2xl bg-amber-soft text-amber transition-transform duration-500 group-hover:-translate-y-0.5">
                  <Icon name={item.icon} size={20} />
                </span>
                <h3 className="mt-6 text-lg font-semibold tracking-tight text-ink">{item.title}</h3>
                <p className="mt-2 text-sm leading-relaxed text-ink-muted">{item.body}</p>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  );
}

const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
const smooth = (value: number) => value * value * (3 - 2 * value);

/*
 * Inside the screen: the four real layers of Remotif Signature, pulled apart in 3D as the section
 * scrolls. Each layer is a real asset: the city still the TV shows, the weather, a frame of the
 * rain-on-glass simulation and the widget layer captured from the TV with an exact alpha matte.
 */
function TearApart() {
  const ref = useRef<HTMLElement | null>(null);
  const [progress, setProgress] = useState(0);
  const [reduced, setReduced] = useState(false);

  useEffect(() => {
    const media = window.matchMedia('(prefers-reduced-motion: reduce)');
    if (media.matches) {
      setReduced(true);
      setProgress(0.82);
      return;
    }
    let frame = 0;
    const update = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const node = ref.current;
        if (!node) return;
        const box = node.getBoundingClientRect();
        const travel = Math.max(1, box.height - window.innerHeight);
        setProgress(clamp01(-box.top / travel));
      });
    };
    update();
    window.addEventListener('scroll', update, { passive: true });
    window.addEventListener('resize', update);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener('scroll', update);
      window.removeEventListener('resize', update);
    };
  }, []);

  const spread = smooth(clamp01((progress - 0.06) / 0.5));
  const active = Math.min(LAYERS.length - 1, Math.floor(clamp01((progress - 0.12) / 0.66) * LAYERS.length));

  return (
    <section
      ref={ref}
      id="inside"
      className={cn('tear hairline-top', reduced ? 'py-24' : 'tear-scroll')}
      aria-labelledby="tear-title"
    >
      <div className={cn(!reduced && 'tear-sticky')}>
        <div className="site-container grid gap-10 lg:grid-cols-12 lg:items-center lg:gap-12">
          <div className="lg:col-span-4">
            <p className="eyebrow">Inside the screen</p>
            <h2 id="tear-title" className="h2 mt-5 max-w-[440px]">
              Four real layers, composed live.
            </h2>
            <ol className="mt-10 grid gap-1">
              {LAYERS.map((layer, index) => (
                <li
                  key={layer.id}
                  className={cn(
                    'relative grid gap-1 rounded-2xl py-3 pl-12 pr-3 transition-colors duration-500',
                    EASE,
                    index === active && 'bg-surface',
                  )}
                >
                  <span
                    className={cn(
                      'absolute left-3 top-3.5 inline-flex size-6 items-center justify-center rounded-full border font-mono text-[11px] transition-colors duration-500',
                      index === active ? 'border-amber bg-amber text-on-amber' : index < active ? 'border-amber/50 text-amber' : 'border-line-strong text-ink-muted',
                    )}
                  >
                    {index + 1}
                  </span>
                  <span className={cn('text-[15px] font-semibold transition-colors', index === active ? 'text-ink' : 'text-ink-muted')}>
                    {layer.name}
                  </span>
                  <span
                    className={cn(
                      'grid text-sm text-ink-soft transition-[grid-template-rows,opacity] duration-500 max-lg:hidden',
                      EASE,
                      index === active ? 'grid-rows-[1fr] opacity-100' : 'grid-rows-[0fr] opacity-0',
                    )}
                  >
                    <span className="overflow-hidden">{layer.body}</span>
                  </span>
                </li>
              ))}
            </ol>
            <p className="mt-6 max-w-[440px] text-xs text-ink-muted">
              Measured on a Sony BRAVIA 4K VH2: 60 frames a second by day and night, clear, rain, snow and storm.
            </p>
          </div>
          <div className="lg:col-span-8">
            <div className="tear-stage" style={{ '--spread': spread } as Vars} aria-hidden="true">
              <div className="tear-group">
                {LAYERS.map((layer, index) => (
                  <div
                    key={layer.id}
                    className={cn('tear-layer', `tear-${layer.id}`, index === active && 'is-active')}
                    style={{ '--i': index } as Vars}
                  >
                    <img src={layer.src} srcSet={layer.srcSet} sizes="(max-width: 1024px) 100vw, 820px" alt="" loading="lazy" decoding="async" />
                    <span className="tear-tag">{layer.name}</span>
                  </div>
                ))}
              </div>
            </div>
            <p className="sr-only">
              Remotif Signature is built from four layers: a photograph of a real city, the live weather, rain on the
              glass and the Home widgets with your apps.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}

const SKY_SIZES = '(max-width: 1280px) 100vw, 1240px';

/** One design under four skies. Day is the live weather; dusk, night and rain use the TV's preview. */
function LiveSky() {
  const { selected, shown, select } = useCrossfade(SKY, SKY_SIZES);
  const index = SKY.findIndex((item) => item.id === selected);
  return (
    <section id="sky" className="section" aria-labelledby="sky-title">
      <div className="site-container">
        <SectionHead
          id="sky-title"
          eyebrow="Live sky"
          title="One design, every kind of day."
          lede="Signature follows the weather where you live: a blue sky when it is clear, the real moon at night, and rain on the glass when it rains outside."
        />

        <div className="relative mt-14 md:mt-20" data-reveal>
          <div className="ambient inset-[8%_3%_-4%]" style={{ backgroundImage: `url(${shown.src})` }} aria-hidden="true" />
          <div className="shot sky-screen rounded-[22px] md:rounded-[28px]">
            <img
              src={shown.src}
              srcSet={shown.srcSet}
              sizes={SKY_SIZES}
              width={1920}
              height={1080}
              alt={shown.alt}
              loading="lazy"
              decoding="async"
              className="aspect-video w-full object-cover"
            />
          </div>
        </div>

        <div className="mx-auto mt-10 max-w-[880px]" data-reveal>
          <ToggleGroup
            type="single"
            value={selected}
            onValueChange={(value) => value && select(value)}
            className="relative grid grid-cols-4"
            aria-label="Show Signature under a different sky"
          >
            <span className="sky-track" aria-hidden="true">
              <span style={{ width: `${(index / (SKY.length - 1)) * 100}%` }} />
            </span>
            {SKY.map((item) => (
              <ToggleGroupItem key={item.id} value={item.id} className="sky-stop group relative flex-col gap-2 rounded-2xl pb-2">
                <span className="flex h-10 items-center">
                  <span className="sky-dot size-3.5 rounded-full border-2 border-line-strong bg-background group-hover:border-ink-muted group-data-[state=on]:border-amber group-data-[state=on]:bg-amber" />
                </span>
                <span className="text-base font-medium text-ink-muted transition-colors group-hover:text-ink-soft group-data-[state=on]:text-ink">
                  {item.label}
                </span>
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          <p className="mt-4 text-center">
            <Source kind="tv">
              {shown.note} · real capture{shown.preview ? ` (${shown.preview})` : ', live weather'}, Sony BRAVIA 4K VH2
            </Source>
          </p>
        </div>
      </div>
    </section>
  );
}

type Step = {
  id: string;
  number: string;
  title: string;
  body: string;
  stages: string[];
  figure: () => React.ReactNode;
};

const STEPS: Step[] = [
  {
    id: 'connect',
    number: '1',
    title: 'Connect, then read the TV',
    body: 'Pair the desktop app with the TV once over your network. Before anything changes, it shows what the TV is displaying, its apps, its health and the latest backup.',
    stages: ['Connect', 'Understand'],
    figure: () => (
      <figure>
        <div className="shot">
          <Capture image={DESKTOP_LIVE.overview} sizes="(max-width: 1024px) 100vw, 800px" />
        </div>
        <figcaption className="mt-4 flex flex-wrap items-center justify-between gap-2">
          <span className="text-sm text-ink-soft">Overview: the TV’s screen live, the TV by area, the latest backup.</span>
          <Source kind="tv">Desktop app connected to the real BRAVIA</Source>
        </figcaption>
      </figure>
    ),
  },
  {
    id: 'compose',
    number: '2',
    title: 'Choose a template or author your own',
    body: 'Start from a template, a copy of the design already on the TV, or a blank Home. Select anything on the canvas and set its type, colour, position and the apps in the dock.',
    stages: ['Choose', 'Author'],
    figure: () => (
      <figure>
        <div className="shot">
          <Capture image={DESKTOP_LIVE.designer} sizes="(max-width: 1024px) 100vw, 800px" />
        </div>
        <figcaption className="mt-4 flex flex-wrap items-center justify-between gap-2">
          <span className="text-sm text-ink-soft">The Designer: every widget laid out live, and what is on the TV right now.</span>
          <Source kind="tv">Desktop app connected to the real BRAVIA</Source>
        </figcaption>
      </figure>
    ),
  },
  {
    id: 'apply',
    number: '3',
    title: 'Preview it for this TV, then apply',
    body: 'Remotif checks the document against the selected TV and shows exactly what it replaces. Nothing is written until you confirm; then it applies and verifies on the TV.',
    stages: ['Preview', 'Apply'],
    figure: () => (
      <div className="grid gap-5 md:grid-cols-2">
        <figure className="min-w-0">
          <div className="shot shot-sm">
            <Capture image={DESKTOP.review} sizes="(max-width: 768px) 100vw, 400px" />
          </div>
          <figcaption className="mt-4 grid gap-2">
            <span className="text-sm text-ink-soft">The review: the TV’s current design, and one change waiting for Confirm.</span>
            <Source kind="tv">Desktop app connected to the real BRAVIA</Source>
          </figcaption>
        </figure>
        <figure className="min-w-0">
          <div className="shot shot-sm">
            <Capture image={TV.connected} sizes="(max-width: 768px) 100vw, 400px" />
          </div>
          <figcaption className="mt-4 grid gap-2">
            <span className="text-sm text-ink-soft">After Confirm: the design is applied and verified on the TV.</span>
            <Source kind="tv">Real capture, Sony BRAVIA 4K VH2</Source>
          </figcaption>
        </figure>
      </div>
    ),
  },
  {
    id: 'undo',
    number: '4',
    title: 'Refine it, or step back exactly',
    body: 'Edit a copy and apply again whenever you like. Every apply keeps the exact previous design and screensaver, so Undo writes those back and checks them on the TV.',
    stages: ['Refine', 'Undo'],
    figure: () => (
      <figure className="grid items-center gap-8 sm:grid-cols-[minmax(0,260px)_minmax(0,1fr)]">
        <div className="mx-auto w-full max-w-[280px] sm:max-w-none">
          <div className="shot shot-phone">
            <img
              src={PHONE_LIVE.undo.src}
              alt={PHONE_LIVE.undo.alt}
              width={780}
              height={1688}
              loading="lazy"
              decoding="async"
              className="aspect-[390/844] w-full object-cover object-top"
            />
          </div>
        </div>
        <figcaption className="grid gap-4">
          <span className="text-2xl font-medium leading-snug tracking-tight text-ink">
            Undo is a confirmation, not a guess: it names the two settings it restores and touches nothing else.
          </span>
          <Source kind="tv">Phone paired with the real BRAVIA · Chrome at phone size</Source>
        </figcaption>
      </figure>
    ),
  },
];

function StageChips({ stages }: { stages: string[] }) {
  return (
    <span className="flex flex-wrap gap-2">
      {stages.map((stage) => (
        <span key={stage} className="rounded-full border border-line-strong px-3 py-0.5 text-xs text-ink-soft">
          {stage}
        </span>
      ))}
    </span>
  );
}

function HowItWorks() {
  const [step, setStep] = useState('connect');
  return (
    <section id="how" className="section hairline-top" aria-labelledby="how-title">
      <div className="site-container">
        <SectionHead
          id="how-title"
          eyebrow="How it works"
          title="Four steps, and an exact way back."
          lede="The desktop app reads the TV before it touches anything, and every change it makes comes with its own way home."
        />

        {/* Phones and tablets: the story reads top to bottom, each step with its own evidence. */}
        <ol className="mt-14 grid gap-20 lg:hidden">
          {STEPS.map((item) => (
            <li key={item.id} className="grid gap-6" data-reveal>
              <div className="grid gap-3">
                <span className="display warm-text text-6xl">0{item.number}</span>
                <h3 className="text-2xl font-semibold tracking-tight text-ink">{item.title}</h3>
                <p className="text-base text-ink-muted">{item.body}</p>
                <StageChips stages={item.stages} />
              </div>
              {item.figure()}
            </li>
          ))}
        </ol>

        {/* Desktop: chapters across the top; the chosen chapter's story and evidence beneath. */}
        <Tabs value={step} onValueChange={setStep} className="mt-20 hidden lg:block" data-reveal>
          <TabsList className="grid grid-cols-4 gap-6" aria-label="How Remotif works">
            {STEPS.map((item) => (
              <TabsTrigger key={item.id} value={item.id} className="group relative grid gap-2 pt-6 text-left">
                <span className="absolute inset-x-0 top-0 h-px overflow-hidden bg-line-strong" aria-hidden="true">
                  <span className={cn('block h-full origin-left scale-x-0 bg-amber transition-transform duration-700 group-data-[state=active]:scale-x-100', EASE)} />
                </span>
                <span className="font-mono text-xs text-ink-muted transition-colors group-data-[state=active]:text-amber">0{item.number}</span>
                <span className="text-lg font-semibold leading-snug tracking-tight text-ink-muted transition-colors group-hover:text-ink-soft group-data-[state=active]:text-ink">
                  {item.title}
                </span>
              </TabsTrigger>
            ))}
          </TabsList>

          {STEPS.map((item) => (
            <TabsContent key={item.id} value={item.id} className="mt-14 grid grid-cols-12 items-start gap-12 data-[state=inactive]:hidden">
              <div className="col-span-4 grid gap-5">
                <span className="display warm-text text-[8rem] leading-none">0{item.number}</span>
                <h3 className="text-3xl font-semibold tracking-tight text-ink">{item.title}</h3>
                <p className="text-base leading-relaxed text-ink-muted">{item.body}</p>
                <StageChips stages={item.stages} />
                <div className="mt-4 flex gap-2">
                  {STEPS.map((other) => (
                    <button
                      key={other.id}
                      type="button"
                      onClick={() => setStep(other.id)}
                      aria-label={`Step ${other.number}: ${other.title}`}
                      className={cn('h-1.5 rounded-full transition-all duration-500', EASE, other.id === item.id ? 'w-8 bg-amber' : 'w-1.5 bg-line-strong hover:bg-ink-muted')}
                    />
                  ))}
                </div>
              </div>
              <div className="col-span-8 min-w-0">{item.figure()}</div>
            </TabsContent>
          ))}
        </Tabs>
      </div>
    </section>
  );
}

function DesignsSection() {
  const [paused, setPaused] = useState(false);
  return (
    <section id="designs" className="section hairline-top overflow-hidden" aria-labelledby="designs-title">
      <div className="site-container">
        <SectionHead
          id="designs-title"
          eyebrow="Designs"
          title="The whole Home is one document you own."
          lede="Remotif Home renders a complete design: type, colour, background, widgets, dock and screensaver. Save your own versions and switch between them."
        />
      </div>

      <div className="relative mt-14 md:mt-20" data-reveal>
        <div className="marquee" data-paused={paused}>
          <div className="marquee-track">
            {[0, 1].map((copy) =>
              TV_DESIGNS.map((item) => (
                <figure key={`${copy}-${item.id}`} className="w-[300px] shrink-0 md:w-[440px]" aria-hidden={copy === 1 ? true : undefined}>
                  <div className="shot shot-sm">
                    <img
                      src={item.src}
                      srcSet={item.srcSet}
                      sizes="(max-width: 768px) 300px, 440px"
                      alt={copy === 0 ? item.alt : ''}
                      width={960}
                      height={540}
                      loading="lazy"
                      decoding="async"
                      className="aspect-video w-full object-cover"
                    />
                  </div>
                  <figcaption className="mt-3 flex items-baseline justify-between gap-2 px-1 text-sm">
                    <span className="font-medium text-ink">{item.name}</span>
                    <span className="text-xs text-ink-muted">Real TV capture{item.preview ? `, ${item.preview}` : ''}</span>
                  </figcaption>
                </figure>
              )),
            )}
          </div>
        </div>
        <div className="site-container mt-2 flex justify-end">
          <button
            type="button"
            onClick={() => setPaused((value) => !value)}
            className="inline-flex min-h-11 items-center gap-2 rounded-full px-3 text-xs text-ink-muted transition-colors hover:text-ink motion-reduce:hidden"
          >
            <Icon name={paused ? 'play' : 'pause'} size={14} />
            {paused ? 'Play the gallery' : 'Pause the gallery'}
          </button>
        </div>
      </div>

      <div className="site-container mt-16 grid gap-10 lg:grid-cols-12 lg:items-center lg:gap-14" data-reveal>
        <figure className="min-w-0 lg:col-span-7">
          <div className="shot">
            <Capture image={DESKTOP_LIVE.templates} sizes="(max-width: 1024px) 100vw, 720px" />
          </div>
          <figcaption className="mt-4">
            <Source kind="tv">Desktop app connected to the real BRAVIA · templates shown as TV captures</Source>
          </figcaption>
        </figure>
        <div className="lg:col-span-5">
          <h3 className="text-3xl font-semibold tracking-tight text-ink">Start from a template, keep what you like.</h3>
          <dl className="mt-8 grid gap-5 text-sm">
            {[
              ['Templates', 'Signature, Almanac, Night Drive, Window Seat, Northern, Broadsheet, Observatory, Departures, Bauhaus, Ma, Terminal, Sunroom, Marquee and Neon Glass.'],
              ['Type', '23 bundled font families under the SIL Open Font License, with weight and tracking.'],
              ['Motion', 'Entrance, focus and ambient motion settings in the same document.'],
              ['Live sky', 'Real cities, the real moon and the live weather, rendered natively on the TV at 60 fps; blob and glitch backdrops too.'],
            ].map(([title, body]) => (
              <div key={title} className="grid gap-1 border-t border-line pt-5">
                <dt className="font-semibold text-ink">{title}</dt>
                <dd className="leading-relaxed text-ink-muted">{body}</dd>
              </div>
            ))}
          </dl>
        </div>
      </div>
    </section>
  );
}

const PATHS: Array<{ label: string; direct: boolean | string; bridge: boolean | string }> = [
  { label: 'Designs: preview, apply, exact Undo', direct: true, bridge: true },
  { label: 'Edit a design on the phone', direct: true, bridge: true },
  { label: 'Direction keys, OK, open an app', direct: true, bridge: true },
  { label: 'Back, Home and menu keys', direct: 'With the TV’s accessibility service', bridge: true },
  { label: 'Volume, playback, power', direct: false, bridge: true },
  { label: 'Live picture of the TV', direct: false, bridge: true },
  { label: 'Clean up, routines, Home layout', direct: false, bridge: true },
  { label: 'Motif', direct: false, bridge: true },
  { label: 'Needs a computer running', direct: 'No', bridge: 'Yes, Remotif desktop' },
];

function Cell({ value }: { value: boolean | string }) {
  if (value === true) return <Icon name="check" size={18} className="text-sage" aria-label="Yes" />;
  if (value === false) return <span className="text-ink-muted" aria-label="No">—</span>;
  return <span className="text-xs text-ink-soft">{value}</span>;
}

function PhoneSection() {
  const phones = [
    { image: PHONE_LIVE.home, label: 'TV direct', caption: 'Paired with the code on the TV: its apps and keys.' },
    { image: PHONE_LIVE.designs, label: 'Designs', caption: 'The design on your TV and every template, as TV captures.' },
    { image: PHONE_LIVE.bridge, label: 'Desktop bridge', caption: 'A live picture of the TV and the full remote.' },
  ];
  return (
    <section id="phone" className="section hairline-top overflow-hidden" aria-labelledby="phone-title">
      <div className="site-container grid gap-14 lg:grid-cols-12 lg:gap-12">
        <div className="min-w-0 lg:col-span-5" data-reveal>
          <p className="eyebrow">On your phone</p>
          <h2 id="phone-title" className="h2 mt-5 max-w-[480px]">
            Change the room from the sofa.
          </h2>
          <p className="lede mt-6 max-w-[440px]">
            The phone app opens in a browser on your network, with no app store. Pair it with the TV directly, or
            through the desktop app when you want everything.
          </p>

          {/* Phones: one row per capability, both paths side by side underneath. */}
          <ul className="panel mt-10 divide-y divide-line sm:hidden" aria-label="What each phone connection can do">
            {PATHS.map((row) => (
              <li key={row.label} className="grid gap-3 p-4">
                <span className="text-sm text-ink">{row.label}</span>
                <span className="grid grid-cols-2 gap-4">
                  <span className="grid gap-1">
                    <span className="text-xs text-ink-muted">TV direct</span>
                    <Cell value={row.direct} />
                  </span>
                  <span className="grid gap-1">
                    <span className="text-xs text-ink-muted">Desktop bridge</span>
                    <Cell value={row.bridge} />
                  </span>
                </span>
              </li>
            ))}
          </ul>

          <div className="panel mt-10 hidden overflow-x-auto sm:block">
            <table className="w-full min-w-[420px] text-left text-sm">
              <caption className="sr-only">What each phone connection can do</caption>
              <thead>
                <tr className="border-b border-line text-xs text-ink-muted">
                  <th scope="col" className="px-4 py-3.5 font-medium">Capability</th>
                  <th scope="col" className="px-4 py-3.5 font-medium">
                    TV direct <span className="text-amber">· preview</span>
                  </th>
                  <th scope="col" className="px-4 py-3.5 font-medium">Desktop bridge</th>
                </tr>
              </thead>
              <tbody>
                {PATHS.map((row) => (
                  <tr key={row.label} className="border-b border-line transition-colors last:border-b-0 hover:bg-surface-2/60">
                    <th scope="row" className="px-4 py-3 font-normal text-ink-soft">{row.label}</th>
                    <td className="px-4 py-3"><Cell value={row.direct} /></td>
                    <td className="px-4 py-3"><Cell value={row.bridge} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="mt-4 max-w-[440px] text-xs text-ink-muted">
            TV direct is a preview path: plain local HTTP with a code shown on the TV, not yet release qualified.
            Pairing, apply and exact Undo have been run against the real TV from Chrome at phone size; a physical
            handset journey is still pending.
          </p>
        </div>

        <div className="relative min-w-0 lg:col-span-7 lg:pt-10" data-reveal>
          <div
            className="pointer-events-none absolute inset-x-[10%] top-[15%] bottom-[20%] -z-10 rounded-full bg-amber/10 blur-[100px]"
            aria-hidden="true"
          />
          <div className="-mx-5 flex snap-x snap-mandatory gap-5 overflow-x-auto px-5 pb-4 sm:mx-0 sm:grid sm:grid-cols-3 sm:overflow-visible sm:px-0">
            {phones.map((phone, index) => (
              <figure key={phone.label} className={cn('w-[230px] shrink-0 snap-center sm:w-auto', index === 1 && 'sm:-translate-y-10', index !== 1 && 'sm:translate-y-6')}>
                <div className="shot shot-phone">
                  <img
                    src={phone.image.src}
                    alt={phone.image.alt}
                    width={780}
                    height={1688}
                    loading="lazy"
                    decoding="async"
                    className="aspect-[390/844] w-full object-cover object-top"
                  />
                </div>
                <figcaption className="mt-4 grid gap-1 px-1">
                  <span className="text-sm font-medium text-ink">{phone.label}</span>
                  <span className="text-xs leading-relaxed text-ink-muted">{phone.caption}</span>
                </figcaption>
              </figure>
            ))}
          </div>
          <p className="mt-10">
            <Source kind="tv">Phone paired with the real BRAVIA · Chrome at phone size</Source>
          </p>
        </div>
      </div>
    </section>
  );
}

const MOTIF = {
  create: {
    label: 'Create',
    request: 'build a warm minimal dashboard with a big clock and my apps',
    caption: 'Ember Hearth, created by Motif and applied to the BRAVIA after a confirmed preview.',
    changes: ['Warm brown background and a large clock', 'Date, a rule and the app shelf', 'Saved in Designs when you apply it'],
  },
  edit: {
    label: 'Edit',
    request: 'make the clock larger and the accent teal',
    caption: 'Neon Glass edited by Motif; the previous design stayed in Undo.',
    changes: ['colour edge  #35E8F3D4 → #2DD4BF4D', 'colour accent  #35E8F3FF → #2DD4BFFF', 'changed widget: clock (style)'],
  },
} as const;

function MotifSection() {
  const [mode, setMode] = useState<'create' | 'edit'>('create');
  const data = MOTIF[mode];
  return (
    <section id="motif" className="section hairline-top" aria-labelledby="motif-title">
      <div className="site-container">
        <SectionHead
          id="motif-title"
          eyebrow={
            <span className="inline-flex items-center gap-2">
              <MotifMark size={16} />
              Motif
            </span>
          }
          title="Describe the change. Read the diff. You apply."
          lede="Motif drafts a complete design document with the model you choose, shows which fields moved, and waits. It never writes to the TV on its own."
        />

        <div className="mt-14 grid gap-10 lg:grid-cols-12 lg:gap-12" data-reveal>
          <div className="min-w-0 lg:col-span-7">
            <ToggleGroup
              type="single"
              value={mode}
              onValueChange={(value) => value && setMode(value as 'create' | 'edit')}
              className="mb-5 flex w-fit items-center gap-1 rounded-full border border-line bg-surface p-1"
              aria-label="Motif example"
            >
              {(['create', 'edit'] as const).map((value) => (
                <ToggleGroupItem
                  key={value}
                  value={value}
                  className="min-h-11 rounded-full px-5 text-sm text-ink-muted transition-colors hover:text-ink data-[state=on]:bg-surface-3 data-[state=on]:text-ink"
                >
                  {MOTIF[value].label}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
            <figure key={mode} className="rise" style={{ '--d': '0ms' } as Vars}>
              {mode === 'create' ? (
                <div className="shot">
                  <img src={MOTIF_TV.create.src} alt={MOTIF_TV.create.alt} width={1920} height={1080} loading="lazy" decoding="async" className="aspect-video w-full object-cover" />
                </div>
              ) : (
                <div className="grid grid-cols-2 gap-3">
                  {[
                    [MOTIF_TV.editBefore, 'Before'],
                    [MOTIF_TV.editAfter, 'After'],
                  ].map(([image, label]) => (
                    <div key={label as string}>
                      <div className="shot shot-sm">
                        <img src={(image as typeof MOTIF_TV.create).src} alt={(image as typeof MOTIF_TV.create).alt} width={1920} height={1080} loading="lazy" decoding="async" className="aspect-video w-full object-cover" />
                      </div>
                      <p className={cn('mt-3 px-1 text-xs', label === 'After' ? 'text-amber' : 'text-ink-muted')}>{label as string}</p>
                    </div>
                  ))}
                </div>
              )}
              <figcaption className="mt-4 flex flex-wrap items-center justify-between gap-2 px-1">
                <span className="text-xs text-ink-muted">{data.caption}</span>
                <Source kind="tv">Real TV capture</Source>
              </figcaption>
            </figure>
          </div>

          <div className="lg:col-span-5">
            <div className="panel overflow-hidden">
              <div className="flex items-center gap-2 border-b border-line px-5 py-3 text-xs text-ink-muted">
                <MotifMark size={14} />
                <span className="font-medium text-ink-soft">Motif</span>
                <span className="ml-auto inline-flex items-center gap-1.5">
                  <span className="size-1.5 rounded-full bg-amber" aria-hidden="true" />
                  Waiting for you
                </span>
              </div>
              <blockquote key={`q-${mode}`} className="rise px-5 py-6" style={{ '--d': '0ms' } as Vars}>
                <p className="text-xl font-medium leading-snug tracking-tight text-ink">“{data.request}”</p>
                <footer className="mt-2 text-xs text-ink-muted">A real Motif request</footer>
              </blockquote>
              <ul className="grid gap-px border-t border-line bg-bg-deep/60 px-5 py-4 font-mono text-xs">
                {data.changes.map((change, index) => (
                  <li
                    key={change}
                    className="rise flex gap-3 py-1 text-ink-soft"
                    style={{ '--d': `${120 + index * 90}ms` } as Vars}
                  >
                    <span className="select-none text-amber" aria-hidden="true">+</span>
                    {change}
                  </li>
                ))}
              </ul>
            </div>
            <figure className="mt-6">
              <div className="shot shot-sm">
                <Capture image={DESKTOP.motifDraft} sizes="(max-width: 1024px) 100vw, 480px" />
              </div>
              <figcaption className="mt-3">
                <Source kind="demo">Motif beside a draft · desktop app, demo profile</Source>
              </figcaption>
            </figure>
            <p className="mt-6 text-xs text-ink-muted">
              Motif needs a model connection you configure; access and billing belong to your provider. It is in
              the desktop app and in the phone app over the desktop bridge, not over TV direct.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}

const CLEAN: Array<{ icon: IconName; title: string; body: string }> = [
  { icon: 'shield', title: 'Clean up', body: 'Review optional apps, ad and tracking cleanup and Private DNS. App data and APKs stay on the TV.' },
  { icon: 'bolt', title: 'Snappier TV', body: 'Shorter animation scales with the previous values saved.' },
  { icon: 'undo', title: 'Backups', body: 'Every reviewed change keeps its own exact restore point.' },
  { icon: 'tv', title: 'Live and remote', body: 'Watch the real screen and press keys from the desktop; the phone gets the same live picture over the bridge.' },
];

function CleanSection() {
  return (
    <section id="clean" className="section hairline-top" aria-labelledby="clean-title">
      <div className="site-container grid gap-14 lg:grid-cols-12 lg:items-center lg:gap-12">
        <div className="lg:col-span-5" data-reveal>
          <p className="eyebrow">Keep it quiet</p>
          <h2 id="clean-title" className="h2 mt-5 max-w-[480px]">
            Turn off what you never open. Keep the record.
          </h2>
          <ul className="mt-10 grid gap-6">
            {CLEAN.map((item) => (
              <li key={item.title} className="flex gap-4">
                <span className="inline-flex size-10 shrink-0 items-center justify-center rounded-xl border border-line bg-surface text-amber">
                  <Icon name={item.icon} size={18} />
                </span>
                <span className="grid gap-1 text-sm">
                  <strong className="text-base font-semibold text-ink">{item.title}</strong>
                  <span className="leading-relaxed text-ink-muted">{item.body}</span>
                </span>
              </li>
            ))}
          </ul>
        </div>
        <figure className="relative min-w-0 lg:col-span-7" data-reveal>
          <div className="shot">
            <Capture image={DESKTOP.backups} sizes="(max-width: 1024px) 100vw, 720px" />
          </div>
          <figcaption className="mt-4">
            <Source kind="demo">Backups timeline · desktop app, demo profile</Source>
          </figcaption>
        </figure>
      </div>
    </section>
  );
}

const SETUP_STEPS = [
  { id: 'developer', number: '1', label: 'Developer mode' },
  { id: 'debugging', number: '2', label: 'Debugging' },
  { id: 'authorize', number: '3', label: 'Authorize' },
  { id: 'connect', number: '4', label: 'Connect Remotif' },
];

function SettingsPath({ parts }: { parts: string[] }) {
  return (
    <span className="inline-flex flex-wrap items-center gap-1 align-middle">
      {parts.map((part, index) => (
        <span key={part} className="inline-flex items-center gap-1">
          <span className="rounded-md border border-line bg-background px-2 py-0.5 text-xs text-ink-soft">{part}</span>
          {index < parts.length - 1 && <Icon name="chevron" size={12} className="text-ink-muted" />}
        </span>
      ))}
    </span>
  );
}

function Callout({ children }: { children: React.ReactNode }) {
  return (
    <div className="mt-6 flex gap-3 rounded-2xl border border-amber/20 bg-amber-soft/40 p-4 text-sm text-ink-soft">
      <Icon name="alert" size={16} className="mt-0.5 shrink-0 text-amber" />
      <div>{children}</div>
    </div>
  );
}

function StepNav({ current, onStep }: { current: string; onStep: (id: string) => void }) {
  const index = SETUP_STEPS.findIndex((item) => item.id === current);
  const prev = SETUP_STEPS[index - 1];
  const next = SETUP_STEPS[index + 1];
  return (
    <div className="mt-8 flex items-center justify-between gap-4 border-t border-line pt-5">
      {prev ? (
        <button type="button" onClick={() => onStep(prev.id)} className="inline-flex min-h-11 items-center gap-2 text-sm text-ink-muted transition-colors hover:text-ink">
          <Icon name="chevron" size={14} className="rotate-180" />
          {prev.label}
        </button>
      ) : (
        <span />
      )}
      {next ? (
        <button
          type="button"
          onClick={() => onStep(next.id)}
          className="inline-flex min-h-11 items-center gap-2 rounded-full border border-line-strong px-4 text-sm font-medium text-ink transition-colors hover:border-amber hover:text-amber"
        >
          Next: {next.label}
          <Icon name="chevron" size={14} />
        </button>
      ) : (
        <span className="inline-flex items-center gap-2 text-sm text-sage">
          <Icon name="check" size={16} />
          That’s everything
        </span>
      )}
    </div>
  );
}

const PANEL = 'panel p-6 md:p-10 data-[state=inactive]:hidden';

function SetupSection() {
  const [step, setStep] = useState('developer');
  const index = SETUP_STEPS.findIndex((item) => item.id === step);
  return (
    <section id="setup" className="section hairline-top" aria-labelledby="setup-title">
      <div className="pointer-events-none absolute inset-x-0 top-0 -z-10 h-[600px] bg-[radial-gradient(50%_60%_at_20%_0%,var(--amber-soft),transparent_70%)]" aria-hidden="true" />
      <div className="site-container">
        <div className="grid gap-12 lg:grid-cols-12 lg:gap-12">
          <div className="lg:col-span-4" data-reveal>
            <p className="eyebrow">Setup</p>
            <h2 id="setup-title" className="h2 mt-5 max-w-[480px]">
              Set up your TV once.
            </h2>
            <p className="lede mt-6 max-w-[400px]">
              Extract the entire ZIP, open Remotif.exe and keep your TV awake on the same network as your computer. Remotif guides you through the TV settings
              it needs to connect.
            </p>

            <div className="panel mt-10 p-6">
              <p className="text-sm font-semibold text-ink">What you need</p>
              <ul className="mt-4 grid gap-3 text-sm text-ink-muted">
                {[
                  ['wifi', 'Your TV and computer on the same network.'],
                  ['system', 'Remotif open on your computer.'],
                  ['tv', 'An Android TV or Google TV, awake and ready to connect.'],
                ].map(([icon, text]) => (
                  <li key={text} className="flex gap-3">
                    <Icon name={icon as IconName} size={16} className="mt-0.5 shrink-0 text-amber" />
                    {text}
                  </li>
                ))}
              </ul>
              <p className="mt-6 border-t border-line pt-4 text-sm text-ink-muted">
                No root and no modified firmware. You can turn developer access off again in the TV’s settings.
              </p>
            </div>
          </div>

          <div className="lg:col-span-8" data-reveal>
            <Tabs value={step} onValueChange={setStep} orientation="vertical" className="grid gap-6 lg:grid-cols-[230px_minmax(0,1fr)]">
              <TabsList className="relative grid h-fit grid-cols-2 gap-2 lg:flex lg:flex-col lg:gap-1" aria-label="TV setup steps">
                <span className="absolute bottom-6 left-[27px] top-6 hidden w-px bg-line-strong lg:block" aria-hidden="true">
                  <span
                    className={cn('block w-full bg-amber transition-[height] duration-700', EASE)}
                    style={{ height: `${(index / (SETUP_STEPS.length - 1)) * 100}%` }}
                  />
                </span>
                {SETUP_STEPS.map((item, itemIndex) => (
                  <TabsTrigger
                    key={item.id}
                    value={item.id}
                    className="group relative flex min-h-12 w-full items-center gap-3 rounded-2xl border border-transparent px-3 py-2 text-left text-sm text-ink-muted transition-colors hover:text-ink-soft data-[state=active]:border-line data-[state=active]:bg-surface data-[state=active]:text-ink"
                  >
                    <span
                      className={cn(
                        'relative z-10 inline-flex size-7 shrink-0 items-center justify-center rounded-full border font-mono text-xs transition-colors duration-500',
                        itemIndex < index ? 'border-amber bg-background text-amber' : 'border-line-strong bg-background text-ink-muted',
                        'group-data-[state=active]:border-amber group-data-[state=active]:bg-amber group-data-[state=active]:text-on-amber',
                      )}
                    >
                      {itemIndex < index ? <Icon name="check" size={12} /> : item.number}
                    </span>
                    <span className="font-medium">{item.label}</span>
                  </TabsTrigger>
                ))}
              </TabsList>

              <div className="min-w-0">
                <TabsContent value="developer" className={PANEL}>
                  <p className="font-mono text-xs text-amber">Step 1 of 4</p>
                  <h3 className="mt-3 text-3xl font-semibold tracking-tight text-ink">Turn on developer options</h3>
                  <p className="mt-4 max-w-[60ch] text-[15px] leading-relaxed text-ink-muted">
                    On Google TV, open <SettingsPath parts={['Settings', 'System', 'About', 'Android TV OS build']} /> and
                    select it repeatedly until the TV reports developer mode. Menus vary by model, region and
                    software version.
                  </p>
                  <Callout>
                    The TV says “You are now a developer”. If the path is not there, check the TV maker’s manual rather
                    than guessing a menu item.
                  </Callout>
                  <StepNav current="developer" onStep={setStep} />
                </TabsContent>

                <TabsContent value="debugging" className={PANEL}>
                  <p className="font-mono text-xs text-amber">Step 2 of 4</p>
                  <h3 className="mt-3 text-3xl font-semibold tracking-tight text-ink">Enable debugging</h3>
                  <p className="mt-4 max-w-[60ch] text-[15px] leading-relaxed text-ink-muted">
                    Open the TV’s Developer options and follow Remotif’s guide for your model. Use{' '}
                    <strong className="font-medium text-ink-soft">Wireless debugging</strong> if the TV offers it;
                    otherwise follow the TV maker’s network-debugging instructions. USB debugging alone does not
                    guarantee a network connection.
                  </p>
                  <Callout>
                    Menu names vary by model. Remotif’s guide and your TV maker’s instructions can help you find
                    the right setting; enabling USB debugging alone may not make the TV visible on the network.
                  </Callout>
                  <StepNav current="debugging" onStep={setStep} />
                </TabsContent>

                <TabsContent value="authorize" className={PANEL}>
                  <p className="font-mono text-xs text-amber">Step 3 of 4</p>
                  <h3 className="mt-3 text-3xl font-semibold tracking-tight text-ink">Authorize this computer</h3>
                  <p className="mt-4 max-w-[60ch] text-[15px] leading-relaxed text-ink-muted">
                    Your TV may ask <strong className="font-medium text-ink-soft">“Allow USB debugging?”</strong>{' '}
                    when Remotif connects. For a computer you trust, choose{' '}
                    <strong className="font-medium text-ink-soft">Always allow from this computer</strong>, then OK.
                  </p>
                  <p className="mt-4 max-w-[60ch] text-[15px] leading-relaxed text-ink-muted">
                    Some TVs use a pairing code instead. Follow Remotif’s guidance if it asks you to pair.
                  </p>
                  <Callout>Keep the TV awake while connecting. Only approve a computer you control.</Callout>
                  <StepNav current="authorize" onStep={setStep} />
                </TabsContent>

                <TabsContent value="connect" className={PANEL}>
                  <p className="font-mono text-xs text-amber">Step 4 of 4</p>
                  <h3 className="mt-3 text-3xl font-semibold tracking-tight text-ink">Connect Remotif</h3>
                  <p className="mt-4 max-w-[60ch] text-[15px] leading-relaxed text-ink-muted">
                    Keep your TV awake and on the same network as your computer. Remotif looks for your TV automatically.
                  </p>
                  <ol className="mt-6 grid gap-3 text-[15px] text-ink-soft">
                    {[
                      'Open Remotif on your computer.',
                      'Choose your TV when it appears.',
                      'If the TV asks, allow this computer to connect.',
                    ].map((text, itemIndex) => (
                      <li key={text} className="flex gap-3">
                        <span className="inline-flex size-6 shrink-0 items-center justify-center rounded-full bg-surface-3 font-mono text-[11px] text-ink-soft">{itemIndex + 1}</span>
                        {text}
                      </li>
                    ))}
                    <li className="flex gap-3">
                      <span className="inline-flex size-6 shrink-0 items-center justify-center rounded-full bg-surface-3 font-mono text-[11px] text-ink-soft">4</span>
                      <span>
                        Follow the guided setup, save your first backup, then choose <strong className="font-medium text-ink">Go to Home</strong>.
                      </span>
                    </li>
                  </ol>
                  <details className="group mt-6 border-t border-line pt-4">
                    <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between gap-3 text-sm text-ink-soft marker:content-none hover:text-ink">
                      TV not showing up?
                      <span className="faq-sign text-ink-muted" aria-hidden="true" />
                    </summary>
                    <p className="mt-3 text-sm text-ink-muted">
                      Check the TV’s debugging settings using the earlier steps, keep it awake, and choose{' '}
                      <strong className="font-medium text-ink-soft">Look for my TV</strong> in Remotif.
                      Some TVs or networks do not support automatic discovery.
                    </p>
                    <p className="mt-3 text-sm text-ink-muted">
                      If it still isn’t listed, choose <strong className="font-medium text-ink-soft">Enter TV address</strong>{' '}
                      and use the connection address shown by your TV, then{' '}
                      <strong className="font-medium text-ink-soft">Connect</strong>.
                    </p>
                    <p className="mt-3 text-sm text-ink-muted">
                      If your TV offers a wireless pairing code, choose{' '}
                      <strong className="font-medium text-ink-soft">My TV shows a pairing code</strong>, enter its
                      pairing address and code, then <strong className="font-medium text-ink-soft">Pair</strong>.
                      Afterward, connect using the address on the main Wireless debugging screen; the pairing and
                      connection addresses can differ. Follow your TV maker’s guidance if it needs an initial USB connection.
                    </p>
                  </details>
                  <StepNav current="connect" onStep={setStep} />
                </TabsContent>
              </div>
            </Tabs>

            <div className="mt-6 flex flex-wrap items-center gap-x-6 gap-y-2 text-xs text-ink-muted lg:pl-[254px]">
              <span>Menus vary by model and firmware.</span>
              <a href="#compatibility" className="text-ink-soft underline decoration-line-strong underline-offset-4 hover:text-ink">
                Check tested TVs
              </a>
              <a href="https://developers.google.com/cast/docs/registration" target="_blank" rel="noreferrer" className="underline decoration-line-strong underline-offset-4 hover:text-ink">
                Google TV developer mode
              </a>
              <a href="https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi" target="_blank" rel="noreferrer" className="underline decoration-line-strong underline-offset-4 hover:text-ink">
                Android connection help
              </a>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}

const COVERAGE = [
  {
    name: 'Sony BRAVIA 4K VH2',
    state: 'Tested',
    tone: 'sage',
    detail: 'Android TV 12, API 31. Designs, native shaders, cleanup, Home, routine and design backups, exact Undo and live preview.',
  },
  {
    name: 'Other Android TV and Google TV',
    state: 'Unverified',
    tone: 'muted',
    detail: 'Google TV Streamer, Chromecast, TCL, Hisense, onn. and others: general Google setup guidance only. Supported features come from what the TV reports, not its brand.',
  },
  { name: 'Fire OS', state: 'Cleanup only', tone: 'danger', detail: 'Reviewed cleanup is possible; Remotif Home cannot be installed.' },
  { name: 'Tizen, webOS, Vega, Roku', state: 'Not supported', tone: 'danger', detail: 'No supported control integration.' },
  {
    name: 'Windows desktop',
    state: 'Qualified',
    tone: 'sage',
    detail: 'Real TV verification runs on Windows. The package is an unsigned portable preview with a development signed launcher.',
  },
  {
    name: 'Linux desktop',
    state: 'Preview',
    tone: 'amber',
    detail: 'Builds from source and runs in a native Wayland window. A design was previewed, applied and verified on the BRAVIA from Fedora; unpackaged.',
  },
  { name: 'macOS desktop', state: 'Unverified', tone: 'muted', detail: 'Set up to build in CI; runtime and real TV use have not been tested.' },
  {
    name: 'iPhone and Android phones',
    state: 'Unverified',
    tone: 'muted',
    detail: 'The phone app has been exercised in Chrome at phone sizes. A physical handset journey is pending.',
  },
] as const;

function CompatibilitySection() {
  return (
    <section id="compatibility" className="section hairline-top" aria-labelledby="compat-title">
      <div className="site-container">
        <SectionHead
          id="compat-title"
          eyebrow="Compatibility"
          title="One tested TV is not six tested brands."
          lede="This is exactly what has been verified, so you can decide before you open a menu."
        />

        <div className="panel mt-14 overflow-hidden" data-reveal>
          <p className="border-b border-line p-6 text-sm leading-6 text-ink-muted">
            Look up your model, OS or firmware in <strong>TVs → Community device notes</strong>.
            The app includes 552 reports from <a className="underline" href="https://cleanyour.tv/">Gathin’s CleanYourTV</a> community.
            Compare your build before changing anything. Reports never select apps for cleanup.{' '}
            <a className="underline" href="https://github.com/Gathin23/cleanyourtv/blob/main/CONTRIBUTING.md#1-add-your-tv-model">Share your TV report</a>
          </p>
          {COVERAGE.map((row) => (
            <div
              key={row.name}
              className="grid gap-2 border-b border-line px-5 py-5 transition-colors last:border-b-0 hover:bg-surface-2/50 md:grid-cols-[1.2fr_0.7fr_2fr] md:items-center md:gap-6 md:px-6"
            >
              <p className="text-[15px] font-medium text-ink">{row.name}</p>
              <span
                className={cn(
                  'inline-flex h-fit w-fit items-center gap-2 rounded-full px-3 py-1 text-xs font-medium',
                  row.tone === 'sage' && 'bg-sage/10 text-sage',
                  row.tone === 'danger' && 'bg-danger-soft text-danger',
                  row.tone === 'amber' && 'bg-amber-soft text-amber',
                  row.tone === 'muted' && 'bg-surface-3 text-ink-muted',
                )}
              >
                <span className="size-1.5 rounded-full bg-current" aria-hidden="true" />
                {row.state}
              </span>
              <p className="text-sm leading-relaxed text-ink-muted">{row.detail}</p>
            </div>
          ))}
        </div>

        <details className="group mt-6" data-reveal>
          <summary className="panel flex min-h-14 cursor-pointer list-none items-center justify-between gap-4 px-6 text-sm font-medium text-ink marker:content-none hover:border-line-strong">
            <span>Every capability and where it runs</span>
            <span className="faq-sign text-ink-muted" aria-hidden="true" />
          </summary>
          <div className="mt-8 grid gap-8 sm:grid-cols-2 lg:grid-cols-4">
            {CAPABILITY_GROUPS.map((group) => (
              <div key={group.title}>
                <h3 className="text-sm font-semibold text-ink">{group.title}</h3>
                <p className="mt-1 text-xs text-ink-muted">{group.note}</p>
                <ul className="mt-3 divide-y divide-line">
                  {group.items.map((item) => (
                    <li key={item.label} className="flex items-start justify-between gap-2 py-2">
                      <span className="text-xs text-ink-muted">{item.label}</span>
                      <PlatformDots values={item.platforms} />
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </div>
          <p className="mt-4 text-xs text-ink-muted">
            D desktop · P phone over the desktop bridge · T TV direct, preview and not in the current release gate.
          </p>
        </details>
      </div>
    </section>
  );
}

function PlatformDots({ values }: { values: PlatformCode[] }) {
  return (
    <span className="flex shrink-0 gap-0.5" aria-label={values.map((value) => PLATFORM_LABEL[value]).join(', ')}>
      {values.map((value) => (
        <span key={value} className="inline-flex size-6 items-center justify-center rounded-md border border-line font-mono text-[11px] text-ink-muted">
          {value}
        </span>
      ))}
    </span>
  );
}

const FAQS = [
  {
    q: 'Do I need to root the TV?',
    a: 'No. Remotif uses the TV’s normal developer connection and Android APIs. The launcher is installed with ADB. No root, no custom firmware and no system wide shell.',
  },
  {
    q: 'What exactly does Undo restore?',
    a: 'Designs save the previous design document, its settings value and the screensaver component. Home layout, routines and cleanup keep their own exact restores. One legacy limitation remains for setup Undo: an app that was originally Default can come back explicitly Enabled.',
  },
  {
    q: 'Can the phone work without the computer?',
    a: 'Yes, in the TV direct preview: pair with the code shown on the TV and use designs, exact Undo, the direction keys and app launching. Clean up, live picture, Home layout, routines, Motif, volume and power need the desktop bridge.',
  },
  {
    q: 'Which TVs does it work with?',
    a: 'Android TV or Google TV with API 26 or newer that reports a Home role. Only a Sony BRAVIA 4K VH2 has been exercised end to end. Other Google TV brands are unverified, Fire OS gets cleanup only, and Tizen, webOS, Vega and Roku are not supported.',
  },
  {
    q: 'Does it remove ads inside streaming apps?',
    a: 'No. It replaces the Home screen, can turn off supported optional apps and can configure ad and tracking cleanup with Private DNS. Ads inside a streaming app are that app’s business.',
  },
  {
    q: 'Why does a shader backdrop look different on my phone?',
    a: 'Shader backgrounds render only in the launcher’s native GPU path on the TV. The desktop and phone previews show the design’s declared fallback. That is a renderer boundary, not a failed sync.',
  },
  {
    q: 'Where does my data go?',
    a: 'TV control stays on your network. Local controls work without an account. Browsing and sharing community designs requires signing in and uses a hosted service. Motif sends your request and the context you give it to the model provider you chose; that provider’s terms and billing apply.',
  },
  {
    q: 'Is this a finished release?',
    a: 'No. The current package is an unsigned desktop preview with a development signed launcher. Production signing, a fresh user setup journey, other TV brands, physical phones and real TV qualification on Linux and macOS are still open.',
  },
];

function FaqSection() {
  const schema = {
    '@context': 'https://schema.org',
    '@type': 'FAQPage',
    mainEntity: FAQS.map((item) => ({
      '@type': 'Question',
      name: item.q,
      acceptedAnswer: { '@type': 'Answer', text: item.a },
    })),
  };
  return (
    <section id="faq" className="section hairline-top" aria-labelledby="faq-title">
      <script type="application/ld+json" dangerouslySetInnerHTML={{ __html: JSON.stringify(schema) }} />
      <div className="site-container grid gap-12 lg:grid-cols-12">
        <div className="lg:col-span-5" data-reveal>
          <p className="eyebrow">FAQ</p>
          <h2 id="faq-title" className="h2 mt-5 max-w-[440px]">
            Questions before you open the menu.
          </h2>
          <p className="lede mt-6 max-w-[400px]">
            The short version: it is a preview, it does not root the TV, and the recovery guarantees are specific.
          </p>
        </div>
        <div className="lg:col-span-7" data-reveal>
          {FAQS.map((item) => (
            <details key={item.q} id={item.q.startsWith('Where does') ? 'privacy' : undefined} className="group border-b border-line first:border-t">
              <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between gap-6 py-5 text-lg font-medium tracking-tight text-ink-soft transition-colors marker:content-none hover:text-ink group-open:text-ink">
                <span>{item.q}</span>
                <span className="faq-sign shrink-0 text-ink-muted transition-colors group-open:text-amber" aria-hidden="true" />
              </summary>
              <p className="max-w-[64ch] pb-6 pr-8 text-[15px] leading-relaxed text-ink-muted">{item.a}</p>
            </details>
          ))}
        </div>
      </div>
    </section>
  );
}

function FinalCta() {
  const night = SKY.find((item) => item.id === 'night') ?? SKY[0];
  return (
    <section className="relative isolate overflow-hidden" aria-labelledby="cta-title">
      <div className="ambient cta-ambient" style={{ backgroundImage: `url(${night.src})` }} aria-hidden="true" />
      <div className="cta-light" aria-hidden="true" />
      <div className="site-container py-28 text-center md:py-44" data-reveal>
        <img src={import.meta.env.BASE_URL + "icons/mark.svg"} alt="" width={48} height={48} className="mx-auto drop-shadow-[0_0_30px_var(--amber)]" />
        <h2 id="cta-title" className="display mx-auto mt-10 max-w-[900px] text-[clamp(2.75rem,1rem+6vw,6rem)]">
          <span className="ink-text">A TV that belongs</span>
          <br />
          <span className="warm-text pr-[0.04em]">to you.</span>
        </h2>
        <p className="lede mx-auto mt-7 max-w-[520px]">
          Turn on developer access, connect Remotif and try one design. The Home you have now is saved first, and Undo
          brings it back exactly.
        </p>
        <div className="mt-10 flex justify-center">
          <Button asChild variant="primary" size="lg" className="rounded-full px-8 text-base font-semibold">
            <a href="#setup">
              {PRIMARY_CTA}
              <Icon name="chevron" size={18} className="rotate-90" />
            </a>
          </Button>
        </div>
        <p className="mt-6 text-sm text-ink-muted">
          No root · Local controls · Backups for Undo
          <span className="mx-2 text-line-strong">|</span>
          Unsigned preview, one Sony BRAVIA tested
        </p>
      </div>
    </section>
  );
}

function Footer() {
  return (
    <footer className="relative overflow-hidden border-t border-line">
      <div className="site-container pt-14 md:pt-20">
        <div className="grid gap-12 md:grid-cols-[1.2fr_1fr_1fr_1fr]">
          <div>
            <Brand />
            <p className="mt-4 max-w-[260px] text-sm text-ink-muted">A local tool that makes the TV in the room yours.</p>
          </div>
          <nav aria-label="Product">
            <h3 className="text-xs font-medium text-ink-muted">Product</h3>
            <div className="mt-4 flex flex-col gap-2.5 text-sm text-ink-soft">
              <a href="#how" className="w-fit hover:text-ink">How it works</a>
              <a href="#designs" className="w-fit hover:text-ink">Designs</a>
              <a href="#phone" className="w-fit hover:text-ink">Phone</a>
              <a href="#motif" className="w-fit hover:text-ink">Motif</a>
            </div>
          </nav>
          <nav aria-label="Set up">
            <h3 className="text-xs font-medium text-ink-muted">Set up</h3>
            <div className="mt-4 flex flex-col gap-2.5 text-sm text-ink-soft">
              <a href="#setup" className="w-fit hover:text-ink">Developer access</a>
              <a href="#compatibility" className="w-fit hover:text-ink">Tested TVs</a>
              <a href="#faq" className="w-fit hover:text-ink">FAQ</a>
              <a href="#privacy" className="w-fit hover:text-ink">Privacy</a>
            </div>
          </nav>
          <nav aria-label="Sources">
            <h3 className="text-xs font-medium text-ink-muted">Sources</h3>
            <div className="mt-4 flex flex-col gap-2.5 text-sm text-ink-soft">
              <a href="https://developers.google.com/cast/docs/registration" target="_blank" rel="noreferrer" className="w-fit hover:text-ink">Google TV developer mode</a>
              <a href="https://developer.android.com/tools/adb#connect-to-a-device-over-wi-fi" target="_blank" rel="noreferrer" className="w-fit hover:text-ink">Android ADB</a>
              <a href="https://developers.google.com/cast/docs/android_tv_receiver/debugging" target="_blank" rel="noreferrer" className="w-fit hover:text-ink">Android TV debugging</a>
            </div>
          </nav>
        </div>
        <div className="mt-14 flex flex-wrap items-center justify-between gap-4 border-t border-line pt-6 text-xs text-ink-muted">
          <span>© 2026 Remotif</span>
          <a className="underline" href="https://github.com/thomaslittle/remotif">Source code and release notes on GitHub</a>
          <span>Outfit and JetBrains Mono · SIL OFL</span>
        </div>
      </div>
      <p className="wordmark mt-6 text-center" aria-hidden="true">
        Remotif
      </p>
    </footer>
  );
}

export function App() {
  const scrolled = useScrolled(8);
  useReveal();

  // A hash link can arrive before the details element it targets is open.
  useEffect(() => {
    const openTarget = () => {
      const node = window.location.hash ? document.querySelector(window.location.hash) : null;
      if (node instanceof HTMLDetailsElement) node.open = true;
    };
    openTarget();
    window.addEventListener('hashchange', openTarget);
    return () => window.removeEventListener('hashchange', openTarget);
  }, []);

  return (
    <>
      <a
        href="#main"
        className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[100] focus:rounded-xl focus:bg-primary focus:px-3 focus:py-2 focus:text-sm focus:text-primary-foreground"
      >
        Skip to content
      </a>
      <Header scrolled={scrolled} />
      <main id="main">
        <Hero />
        <Manifesto />
        <TearApart />
        <LiveSky />
        <HowItWorks />
        <DesignsSection />
        <PhoneSection />
        <MotifSection />
        <CleanSection />
        <SetupSection />
        <CompatibilitySection />
        <FaqSection />
        <FinalCta />
      </main>
      <Footer />
    </>
  );
}
