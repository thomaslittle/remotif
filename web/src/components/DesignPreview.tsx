import type { CSSProperties, ReactNode } from 'react';
import { previewFontStack, type DesignDocument } from '../lib/custom-designs';
import { prettyPackage } from '../lib/format';
import type { DesignVisual } from '../lib/types';
import { cn } from '@/lib/utils';

/*
 * Browser-side miniatures of a design. They read the document's own palette, type tokens and
 * widget rectangles, but they are layouts, not TV renders: design fonts are approximated with the
 * app's bundled faces, images and shaders are placeholders (except the photographic city, which
 * is the TV's own still), and app tiles are generic. Every place that shows one says so.
 *
 * Built-in templates also have real renders: 960x540 captures from a Sony BRAVIA running each
 * template (public/designs), shown wherever the design is an unmodified built-in.
 */

/** Built-in templates with a TV capture in public/designs/<id>.webp. */
export const TEMPLATE_RENDERS = new Set([
  'remotif-signature', 'almanac', 'night-drive', 'window-seat', 'northern', 'helios', 'shakedown', 'canvas-lab', 'broadsheet',
  'departures', 'bauhaus', 'ma', 'terminal', 'sunroom', 'marquee', 'neon-glass',
]);

export function templateRender(id: unknown): string | null {
  return typeof id === 'string' && TEMPLATE_RENDERS.has(id)
    ? `${import.meta.env.BASE_URL}designs/${id}.webp`
    : null;
}

/** The TV's own capture of a built-in template; the palette miniature when there is none. */
export function TemplateRender({
  id,
  visual,
  name,
  className,
}: {
  id: string;
  visual: DesignVisual;
  name?: string;
  className?: string;
}) {
  const src = templateRender(id);
  if (!src) return <DesignThumb visual={visual} name={name} className={className} />;
  return (
    <span className={cn('design-mini is-render', className)} aria-hidden="true">
      <img src={src} alt="" loading="lazy" decoding="async" />
    </span>
  );
}

/** The photographic city an atmos design shows right now (day or night still), if any. */
function cityStill(document: DesignDocument): string | null {
  const shader = obj((document as Obj).shader);
  if (shader.name !== 'atmos') return null;
  const backdrop = shader.backdrop;
  if (backdrop !== 'city' && backdrop !== 'neon') return null;
  const hour = new Date().getHours();
  const day = backdrop === 'city' && hour >= 7 && hour < 18;
  return `${import.meta.env.BASE_URL}atmos/city-${day ? 'day' : 'night'}.webp`;
}

type Obj = Record<string, unknown>;
const obj = (value: unknown): Obj =>
  value && typeof value === 'object' && !Array.isArray(value) ? (value as Obj) : {};

const CANVAS_W = 1920;
const CANVAS_H = 1080;

function resolveColor(colors: Obj, value: unknown, fallback: string): string {
  if (typeof value !== 'string' || !value) return fallback;
  if (value.startsWith('#')) return value;
  const token = colors[value];
  return typeof token === 'string' ? token : fallback;
}

function cq(px: number): string {
  return `${((px / CANVAS_W) * 100).toFixed(3)}cqw`;
}

/** A layout miniature of a full design document, positioned from its widget rectangles. */
export function LayoutPreview({
  document,
  className,
  selected,
  label,
}: {
  document: DesignDocument;
  className?: string;
  selected?: string | null;
  label?: ReactNode;
}) {
  const theme = obj(document.theme);
  const colors = obj(theme.colors);
  const fonts = obj(theme.fonts);
  const home = obj(obj(document.surfaces).home);
  const background = obj(home.background);
  const widgets = (Array.isArray(home.widgets) ? (home.widgets as Obj[]) : [])
    .filter((widget) => widget.visible !== false)
    .slice()
    .sort((a, b) => Number(a.z ?? 0) - Number(b.z ?? 0));

  const bg = resolveColor(colors, colors.bg, '#17130F');
  const source = typeof background.source === 'string' ? background.source : 'solid';
  const pictured = source !== 'solid' && !source.startsWith('#');
  const surface = source.startsWith('#') ? source : bg;
  const text = resolveColor(colors, 'text', '#F7F1E6');
  const city = cityStill(document);

  return (
    <div
      className={cn('layout-preview', className)}
      style={{ background: surface, color: text }}
      role="img"
      aria-label="Layout preview of this design, drawn in the browser"
    >
      {city ? (
        <img className="layout-preview-city" src={city} alt="" aria-hidden="true" />
      ) : pictured && (
        <span className="layout-preview-image" aria-hidden="true" />
      )}
      {typeof background.scrim === 'number' && background.scrim > 0 && pictured && !city && (
        <span
          className="layout-preview-scrim"
          style={{ background: resolveColor(colors, background.scrimColor, '#000000'), opacity: Math.min(0.85, Number(background.scrim)) }}
          aria-hidden="true"
        />
      )}
      {widgets.map((widget, index) => (
        <LayoutWidget
          key={`${String(widget.id ?? index)}-${index}`}
          widget={widget}
          colors={colors}
          fonts={fonts}
          selected={selected === widget.id}
        />
      ))}
      {label && <span className="layout-preview-label">{label}</span>}
    </div>
  );
}

function LayoutWidget({
  widget,
  colors,
  fonts,
  selected,
}: {
  widget: Obj;
  colors: Obj;
  fonts: Obj;
  selected: boolean;
}) {
  const rect = obj(widget.rect);
  const style = obj(widget.style);
  const props = obj(widget.props);
  const x = Number(rect.x ?? 0);
  const y = Number(rect.y ?? 0);
  const w = Math.max(8, Number(rect.w ?? 200));
  const h = Math.max(4, Number(rect.h ?? 80));
  const fontToken = typeof style.font === 'string' ? style.font : 'body';
  const font = obj(fonts[fontToken]);
  const family = typeof font.family === 'string' ? font.family : 'Outfit';
  const color = resolveColor(colors, style.color, resolveColor(colors, 'text', '#F7F1E6'));
  const accent = resolveColor(colors, 'accent', '#E8A31A');
  const muted = resolveColor(colors, 'muted', '#C7B9A6');
  const panel = style.background ? resolveColor(colors, style.background, 'transparent') : 'transparent';
  const size = Math.min(Number(font.size ?? 40), h * 0.92);
  const type = String(widget.type ?? 'text');

  const box: CSSProperties = {
    left: `${(x / CANVAS_W) * 100}%`,
    top: `${(y / CANVAS_H) * 100}%`,
    width: `${(Math.min(w, CANVAS_W - x) / CANVAS_W) * 100}%`,
    height: `${(Math.min(h, CANVAS_H - y) / CANVAS_H) * 100}%`,
    color,
    fontFamily: previewFontStack(family),
    fontWeight: Number(font.weight ?? 400),
    fontSize: cq(size),
    letterSpacing: typeof font.tracking === 'number' ? `${font.tracking}em` : undefined,
    textTransform: font.case === 'upper' ? 'uppercase' : undefined,
    background: panel,
    borderRadius: style.radius ? cq(Number(style.radius)) : undefined,
    padding: style.padding ? cq(Number(style.padding)) : undefined,
  };

  let content: ReactNode = null;
  switch (type) {
    case 'clock':
      content = props.format === '12h' ? '9:04' : '21:04';
      break;
    case 'date':
      content = 'Saturday 24 October';
      break;
    case 'greeting':
      content = String(props.evening ?? 'Good evening');
      break;
    case 'text':
      content = String(props.text ?? 'Text');
      break;
    case 'quote':
      content = `“${String(props.quote ?? 'A quiet line.')}”`;
      break;
    case 'weather':
      content = '18° · Clear';
      break;
    case 'forecast':
      content = props.style === 'rows' ? (
        <span className="lp-rows">
          {['Today 18° 9°', 'Mon 17° 8°', 'Tue 15° 9°', 'Wed 14° 7°'].slice(0, Number(props.days ?? 4)).map((row) => (
            <span key={row}>{row}</span>
          ))}
        </span>
      ) : 'Today 18° · Mon 17° · Tue 15°';
      break;
    case 'worldclock': {
      const zones = Array.isArray(props.zones) ? (props.zones as string[]) : [];
      content = (
        <span className="lp-rows">
          {zones.slice(0, 3).map((zone) => (
            <span key={zone}>{zone.split('=')[0]}</span>
          ))}
        </span>
      );
      break;
    }
    case 'moon':
      content = 'Waxing gibbous';
      break;
    case 'sun':
      content = 'Sunset 18:12';
      break;
    case 'system':
      content = 'Inputs · Wi-Fi · Settings';
      break;
    case 'divider':
      content = <span className="lp-divider" style={{ background: muted }} />;
      break;
    case 'progress':
      content = (
        <span className="lp-progress" style={{ background: `${muted}55` }}>
          <span style={{ background: accent }} />
        </span>
      );
      break;
    case 'image':
      content = <span className="lp-image">Image</span>;
      break;
    case 'shape':
      box.background = panel === 'transparent' ? accent : panel;
      break;
    case 'dock':
    case 'applist': {
      const apps = Array.isArray(props.apps) ? (props.apps as string[]) : [];
      const columns = Number(props.columns ?? 0) || (type === 'dock' ? Math.max(4, Math.min(6, apps.length || 5)) : 3);
      const rows = type === 'applist' ? Number(props.rows ?? 0) || 2 : 1;
      const count = Math.min(columns * rows, 18);
      const labels = props.showLabels !== false;
      content = (
        <span className="lp-tiles" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
          {Array.from({ length: count }).map((_, index) => (
            <span
              key={index}
              className="lp-tile"
              style={{
                border: 'none',
                borderRadius: '18%',
                background: `color-mix(in srgb, ${index === 0 ? accent : muted} ${index === 0 ? 80 : 50}%, transparent)`,
              }}
            >
              {labels && <em>{apps[index] ? prettyPackage(apps[index]) : 'App'}</em>}
            </span>
          ))}
        </span>
      );
      break;
    }
    default:
      content = type;
  }

  return (
    <span className={cn('lp-widget', `is-${type}`, selected && 'is-selected')} style={box}>
      {content}
    </span>
  );
}

/** A compact miniature for a catalog entry, from its summarised palette only. */
export function DesignThumb({
  visual,
  name,
  className,
}: {
  visual: DesignVisual;
  name?: string;
  className?: string;
}) {
  const display = previewFontStack(visual.fonts[0]);
  const label = previewFontStack(visual.fonts[1] ?? visual.fonts[0]);
  return (
    <span
      className={cn('design-mini', className)}
      style={{ background: visual.background, color: visual.text }}
      aria-hidden="true"
    >
      <span className="design-mini-top" style={{ color: visual.muted, fontFamily: label }}>
        <span>{name ?? 'Home'}</span>
        <span>Sat 24</span>
      </span>
      <span className="design-mini-time" style={{ fontFamily: display }}>
        21:04
      </span>
      <span className="design-mini-rule" style={{ background: visual.accent }} />
      <span className="design-mini-dock">
        {[visual.accent, visual.muted, visual.muted, visual.muted].map((color, index) => (
          <span key={index} style={{ background: `${color}${index === 0 ? '' : '55'}` }} />
        ))}
      </span>
    </span>
  );
}
