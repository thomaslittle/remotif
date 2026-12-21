// Every image here is a capture of the real product, or a direct crop of one. Sources and the
// exact capture conditions are listed in landing/CAPTURE-SOURCES.md. Captions on the page say
// which ones come from a real TV, which from the desktop app's demo profile, and which from the
// phone app's demo data.

import orbital1600 from '../assets/tv/orbital-journal-1600.webp';
import orbital960 from '../assets/tv/orbital-journal-960.webp';
import orbitalJpg from '../assets/tv/orbital-journal-960.jpg';
import connected1600 from '../assets/tv/connected-1600.webp';
import connected960 from '../assets/tv/connected-960.webp';
import connectedJpg from '../assets/tv/connected-960.jpg';
import broadsheet1920 from '../assets/tv/broadsheet-1920.webp';
import broadsheet960 from '../assets/tv/broadsheet-960.webp';
import departures1920 from '../assets/tv/departures-1920.webp';
import departures960 from '../assets/tv/departures-960.webp';
import neon1920 from '../assets/tv/neon-glass-1920.webp';
import neon960 from '../assets/tv/neon-glass-960.webp';
import emberHearth from '../assets/tv/ember-hearth-1920.webp';
import motifBefore from '../assets/tv/motif-before-1920.webp';
import motifAfter from '../assets/tv/motif-after-1920.webp';
import review1258 from '../assets/desktop/review-1258.webp';
import review800 from '../assets/desktop/review-800.webp';
import reviewJpg from '../assets/desktop/review-800.jpg';
import overview1258 from '../assets/desktop/overview-1258.webp';
import overview800 from '../assets/desktop/overview-800.webp';
import overviewJpg from '../assets/desktop/overview-800.jpg';
import designer1258 from '../assets/desktop/designer-1258.webp';
import designer800 from '../assets/desktop/designer-800.webp';
import designerJpg from '../assets/desktop/designer-800.jpg';
import templates1258 from '../assets/desktop/templates-1258.webp';
import templates800 from '../assets/desktop/templates-800.webp';
import templatesJpg from '../assets/desktop/templates-800.jpg';
import motifDraft1258 from '../assets/desktop/motif-draft-1258.webp';
import motifDraft800 from '../assets/desktop/motif-draft-800.webp';
import motifDraftJpg from '../assets/desktop/motif-draft-800.jpg';
import backups1258 from '../assets/desktop/backups-1258.webp';
import backups800 from '../assets/desktop/backups-800.webp';
import backupsJpg from '../assets/desktop/backups-800.jpg';
import phoneDesigns from '../assets/phone/designs-780.webp';
import phoneHome from '../assets/phone/home-780.webp';
import phoneEditor from '../assets/phone/editor-780.webp';
import phoneUndo from '../assets/phone/undo-780.webp';
import sigDay1920 from '../assets/tv/signature-day-1920.webp';
import sigDay960 from '../assets/tv/signature-day-960.webp';
import sigDayJpg from '../assets/tv/signature-day-960.jpg';
import sigNight1920 from '../assets/tv/signature-night-1920.webp';
import sigNight960 from '../assets/tv/signature-night-960.webp';
import sigRain1920 from '../assets/tv/signature-rain-1920.webp';
import sigRain960 from '../assets/tv/signature-rain-960.webp';
import sigDusk1920 from '../assets/tv/signature-dusk-1920.webp';
import sigDusk960 from '../assets/tv/signature-dusk-960.webp';
import nightDrive1920 from '../assets/tv/night-drive-1920.webp';
import nightDrive960 from '../assets/tv/night-drive-960.webp';
import almanac1920 from '../assets/tv/almanac-1920.webp';
import almanac960 from '../assets/tv/almanac-960.webp';
import windowSeat1920 from '../assets/tv/window-seat-1920.webp';
import windowSeat960 from '../assets/tv/window-seat-960.webp';
import layerCity1920 from '../assets/layers/city-1920.webp';
import layerCity960 from '../assets/layers/city-960.webp';
import layerWeather1920 from '../assets/layers/weather-1920.webp';
import layerWeather960 from '../assets/layers/weather-960.webp';
import layerGlass1920 from '../assets/layers/glass-1920.webp';
import layerGlass960 from '../assets/layers/glass-960.webp';
import layerWidgets1920 from '../assets/layers/widgets-1920.webp';
import layerWidgets960 from '../assets/layers/widgets-960.webp';
import overviewLive1258 from '../assets/desktop/overview-live-1258.webp';
import overviewLive800 from '../assets/desktop/overview-live-800.webp';
import overviewLiveJpg from '../assets/desktop/overview-live-800.jpg';
import templatesLive1258 from '../assets/desktop/templates-live-1258.webp';
import templatesLive800 from '../assets/desktop/templates-live-800.webp';
import templatesLiveJpg from '../assets/desktop/templates-live-800.jpg';
import designerLive1258 from '../assets/desktop/designer-live-1258.webp';
import designerLive800 from '../assets/desktop/designer-live-800.webp';
import designerLiveJpg from '../assets/desktop/designer-live-800.jpg';
import liveTv1258 from '../assets/desktop/livetv-live-1258.webp';
import liveTv800 from '../assets/desktop/livetv-live-800.webp';
import liveTvJpg from '../assets/desktop/livetv-live-800.jpg';
import phoneHomeTv from '../assets/phone/home-tv-780.webp';
import phoneDesignsTv from '../assets/phone/designs-tv-780.webp';
import phoneBridgeLive from '../assets/phone/bridge-live-780.webp';
import phoneUndoTv from '../assets/phone/undo-tv-780.webp';

/** A responsive image: WebP candidates plus a JPEG fallback for the `<img>` itself. */
export type Shot = {
  webp: string;
  fallback: string;
  width: number;
  height: number;
  alt: string;
};

function shot(large: string, small: string, fallback: string, largeWidth: number, smallWidth: number, ratio: number, alt: string): Shot & { srcSet: string } {
  return {
    webp: `${small} ${smallWidth}w, ${large} ${largeWidth}w`,
    srcSet: `${small} ${smallWidth}w, ${large} ${largeWidth}w`,
    fallback,
    width: largeWidth,
    height: Math.round(largeWidth / ratio),
    alt,
  };
}

export const TV = {
  orbital: shot(
    orbital1600,
    orbital960,
    orbitalJpg,
    1600,
    960,
    16 / 9,
    'Orbital Journal on a Sony BRAVIA: a large serif headline reading “Earth, in motion.” over a NASA photograph of an aurora seen from orbit, a restrained clock, an ISS position map, the moon phase and a two app launch shelf.',
  ),
  connected: shot(
    connected1600,
    connected960,
    connectedJpg,
    1600,
    960,
    16 / 9,
    'Orbital Journal on the BRAVIA after Confirm: the serif headline, an image caption and credit, the ISS map and readout, the moon phase and the app shelf with SmartTube focused, over a NASA photograph from the space station.',
  ),
};

export type TvDesign = {
  id: string;
  name: string;
  note: string;
  swatch: string;
  src: string;
  srcSet: string;
  alt: string;
  /** Shown on demand with the TV's night or weather preview rather than live conditions. */
  preview?: string;
};

export const TV_DESIGNS: TvDesign[] = [
  {
    id: 'signature-day',
    name: 'Signature',
    note: 'Düsseldorf by day, under the live sky',
    swatch: '#f0b45c',
    src: sigDayJpg,
    srcSet: `${sigDay960} 960w, ${sigDay1920} 1920w`,
    alt: 'Remotif Signature on a Sony BRAVIA by day: a real photograph of Düsseldorf’s Medienhafen and the Rheinturm under a clear blue sky, a large clock, an animated sun beside 67°, a glass panel with the days ahead and the time in Düsseldorf and Shanghai, and a dock of Spotify, Netflix, Twitch and Plex.',
  },
  {
    id: 'signature-night',
    name: 'Signature at night',
    note: 'Shanghai by night, with the real moon',
    swatch: '#8f7cff',
    src: sigNight960,
    srcSet: `${sigNight960} 960w, ${sigNight1920} 1920w`,
    preview: 'night preview',
    alt: 'Remotif Signature at night on the BRAVIA: Shanghai’s Pudong skyline with the Oriental Pearl and Shanghai Tower lit up, the moon in the sky, the clock, weather, the days ahead and the app dock.',
  },
  {
    id: 'signature-rain',
    name: 'In the rain',
    note: 'Rain on the glass when it rains outside',
    swatch: '#7fa7c9',
    src: sigRain960,
    srcSet: `${sigRain960} 960w, ${sigRain1920} 1920w`,
    preview: 'rain preview',
    alt: 'Remotif Signature on a rainy night: rain streaks and droplets on the glass refract the lit Pudong skyline behind the clock and widgets.',
  },
  {
    id: 'night-drive',
    name: 'Night Drive',
    note: 'Neon skyline, bold geometric time',
    swatch: '#ff4fa3',
    src: nightDrive960,
    srcSet: `${nightDrive960} 960w, ${nightDrive1920} 1920w`,
    alt: 'The Night Drive design on the BRAVIA: Pudong at night, a bold geometric clock at the bottom left, a glass weather panel with a five-day forecast and an app dock with a neon focus ring.',
  },
  {
    id: 'almanac',
    name: 'Almanac',
    note: 'Every useful thing about today',
    swatch: '#e9c9a0',
    src: almanac960,
    srcSet: `${almanac960} 960w, ${almanac1920} 1920w`,
    alt: 'The Almanac design on the BRAVIA: a clock, an animated sun and 66°, a five-day range chart, the sun’s arc, the real moon phase, a day ring, world clocks, the month and a four-day forecast over a live sky.',
  },
  {
    id: 'orbital-journal',
    name: 'Orbital Journal',
    note: 'Editorial astronomy, made in Remotif',
    swatch: '#e9c9a0',
    src: orbitalJpg,
    srcSet: `${orbital960} 960w, ${orbital1600} 1600w`,
    alt: TV.orbital.alt,
  },
  {
    id: 'broadsheet',
    name: 'Broadsheet',
    note: 'Midcentury front page',
    swatch: '#b8321c',
    src: broadsheet960,
    srcSet: `${broadsheet960} 960w, ${broadsheet1920} 1920w`,
    alt: 'The Broadsheet Home design on a Sony BRAVIA. A cream newspaper front page headed “The Living Room”, with a photograph of a hoverfly, a lead story from history, a wire list and an app dock styled as a table of contents.',
  },
  {
    id: 'departures',
    name: 'Departures',
    note: 'Station signage',
    swatch: '#fccc0a',
    src: departures960,
    srcSet: `${departures960} 960w, ${departures1920} 1920w`,
    alt: 'The Departures Home design on a Sony BRAVIA. A split flap clock and a departures board list installed apps in yellow, red and green on charcoal.',
  },
  {
    id: 'neon-glass',
    name: 'Neon Glass',
    note: 'Native shader backdrop',
    swatch: '#35e8f3',
    src: neon960,
    srcSet: `${neon960} 960w, ${neon1920} 1920w`,
    alt: 'The Neon Glass Home design on a Sony BRAVIA. A teal and plum shader aurora behind smoked glass panels holding a large clock, weather, a short app list and a dock.',
  },
];

export const LAYERS = [
  {
    id: 'city',
    name: 'A real city',
    body: 'CC0 photographs of Düsseldorf by day and Shanghai by night, reprojected for the TV and sharp at full 1080p. The view turns a little as you move the focus.',
    src: layerCity960,
    srcSet: `${layerCity960} 960w, ${layerCity1920} 1920w`,
  },
  {
    id: 'weather',
    name: 'The live weather',
    body: 'Rain, snow, fog and lightning follow the forecast for your location, and the sky turns blue when it is clear outside.',
    src: layerWeather960,
    srcSet: `${layerWeather960} 960w, ${layerWeather1920} 1920w`,
  },
  {
    id: 'glass',
    name: 'Rain on the glass',
    body: 'A physical rain-on-glass simulation, decoded on the TV’s video chip and refracting the city through every drop.',
    src: layerGlass960,
    srcSet: `${layerGlass960} 960w, ${layerGlass1920} 1920w`,
  },
  {
    id: 'widgets',
    name: 'Your Home',
    body: 'Native widgets: the clock, an animated weather glyph, the days ahead, world clocks and your own apps, with a focus glow you can steer from the sofa.',
    src: layerWidgets960,
    srcSet: `${layerWidgets960} 960w, ${layerWidgets1920} 1920w`,
  },
];

const designById = (id: string) => TV_DESIGNS.find((item) => item.id === id)!;

/** Remotif Signature under each sky it renders. Only day is live weather; the rest use the TV's preview override. */
export const SKY = [
  { ...designById('signature-day'), id: 'day', label: 'Day' },
  {
    id: 'dusk',
    label: 'Dusk',
    name: 'Signature at dusk',
    note: 'Shanghai as the evening comes in',
    preview: 'dusk preview',
    src: sigDusk960,
    srcSet: `${sigDusk960} 960w, ${sigDusk1920} 1920w`,
    alt: 'Remotif Signature at dusk on the BRAVIA: Pudong under a violet evening sky with the moon rising, “Good evening”, the clock, a crescent beside 68°, the days ahead and the app dock.',
  },
  { ...designById('signature-night'), id: 'night', label: 'Night' },
  { ...designById('signature-rain'), id: 'rain', label: 'Rain' },
];

export const DESKTOP_LIVE = {
  overview: shot(overviewLive1258, overviewLive800, overviewLiveJpg, 1258, 800, 1280 / 800,
    'The Remotif desktop app connected to a Sony BRAVIA 4K VH2: the Overview shows the TV’s screen live, with Remotif Signature over Düsseldorf, and the TV by area: Designs, Clean up, Live and Library.'),
  templates: shot(templatesLive1258, templatesLive800, templatesLiveJpg, 1258, 800, 1438 / 880,
    'The desktop Designs page: the current TV design as a real TV screenshot, your saved designs, and templates shown as captures from a TV running each one.'),
  designer: shot(designerLive1258, designerLive800, designerLiveJpg, 1258, 800, 1438 / 1000,
    'The desktop designer editing an Almanac draft with a live layout of every widget, and the apply bar showing what is on the TV with Preview and Apply to TV.'),
  liveTv: shot(liveTv1258, liveTv800, liveTvJpg, 1258, 800, 1280 / 800,
    'Live TV in the desktop app: the BRAVIA’s screen streamed to the computer with a remote under it.'),
};

export const PHONE_LIVE = {
  home: { src: phoneHomeTv, alt: 'The Remotif phone app paired directly with the TV: “Live · Paired with the TV directly”, the TV’s name, Home, Back and Recents, and the apps on the TV.' },
  designs: { src: phoneDesignsTv, alt: 'The phone Designs screen: Remotif Signature on the TV as a capture from the TV, and templates shown as real TV captures.' },
  bridge: { src: phoneBridgeLive, alt: 'The phone through the desktop bridge: a live stream of the TV at 13 fps showing Remotif Signature, the design on the TV and a quick remote.' },
  undo: { src: phoneUndoTv, alt: 'The phone asking “Restore the previous design?” after applying Almanac to the TV, with Restore.' },
};

export const DESKTOP = {
  review: shot(
    review1258,
    review800,
    reviewJpg,
    1258,
    800,
    1258 / 770,
    'The Remotif desktop app connected to a BRAVIA 4K VH2. Designs shows the current TV design, Orbital Journal, as a real TV screenshot, and the Motif panel holds a “Review launcher design” card with Cancel and Confirm design buttons.',
  ),
  overview: shot(
    overview1258,
    overview800,
    overviewJpg,
    1258,
    800,
    1280 / 778,
    'The desktop Overview for a TV named Living Room BRAVIA, in the demo profile: what is on screen now, the TV by area (Designs, Clean up, Live, Library) and the latest backup. Demo images are marked “not your TV”.',
  ),
  designer: shot(
    designer1258,
    designer800,
    designerJpg,
    1258,
    800,
    1258 / 778,
    'The Remotif Designer editing the Broadsheet template in the demo profile. The masthead is selected on the canvas and the inspector shows its position, size, layer, visibility and font.',
  ),
  templates: shot(
    templates1258,
    templates800,
    templatesJpg,
    1258,
    800,
    1258 / 776,
    'The desktop Designs library in the demo profile: Broadsheet, Departures, Bauhaus, Ma, Terminal and Sunroom templates, each rendered as a layout on the computer.',
  ),
  motifDraft: shot(
    motifDraft1258,
    motifDraft800,
    motifDraftJpg,
    1258,
    800,
    1258 / 777,
    'Motif open beside the Broadsheet draft in the desktop app, demo profile. A “Drafting: Broadsheet” chip shows the context; the note says preview and explicit Apply remain yours.',
  ),
  backups: shot(
    backups1258,
    backups800,
    backupsJpg,
    1258,
    800,
    1280 / 778,
    'The desktop Backups timeline in the demo profile: “Before preset: Clean”, “Before widget changes” and “Original setup”, with the restore scope in the inspector.',
  ),
};

export const PHONE = {
  designs: {
    src: phoneDesigns,
    alt: 'The Remotif phone app Designs screen with demo data: the design on the TV with an “On your TV” chip, Edit a copy and Undo last apply, then templates.',
  },
  home: {
    src: phoneHome,
    alt: 'The Remotif phone app Home screen with demo data: the TV name, a labelled demo frame, the design on the TV and a quick remote.',
  },
  editor: {
    src: phoneEditor,
    alt: 'The Remotif phone app design editor with demo data: a layout preview of the draft, a “New draft · not saved” chip, where the design is now (draft, saved, previewed, on your TV), and Save and Preview for TV buttons.',
  },
  undo: {
    src: phoneUndo,
    alt: 'The Remotif phone app with demo data, asking “Restore the previous design?”: the exact saved design value and screensaver component, with Keep this design and Restore buttons.',
  },
};

export const MOTIF_TV = {
  create: {
    src: emberHearth,
    alt: 'The Ember Hearth dashboard that Motif created, rendered on the BRAVIA: a warm brown background, large serif clock, date, a rule and a four app dock.',
  },
  editBefore: {
    src: motifBefore,
    alt: 'The active Neon Glass design on the BRAVIA before a Motif edit, with a teal accent and a smaller clock.',
  },
  editAfter: {
    src: motifAfter,
    alt: 'The same Neon Glass design after the Motif edit, with a larger clock and a cooler teal accent, rendered on the BRAVIA.',
  },
};
