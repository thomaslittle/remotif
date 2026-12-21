#!/usr/bin/env node
/**
 * Design-review capture set for the phone app and the landing page.
 *
 *   npm run dev -- --port 5173            # phone app (dev server, demo transport available)
 *   npm run landing:dev                   # landing on 5174
 *   node scripts/ui-review-capture.mjs --out ../docs/ui-review/2026-10-24/web/after
 *
 * App screens use the DEV-ONLY demo transport (`?demo=<scenario>`): every capture is demo data,
 * labelled "Demo" inside the app, and no TV or bridge is contacted.
 *
 * Options: --app <url> --landing <url> --out <dir> --only app|landing --widths 390,768,1440
 *          --filter <name> --tall (app screens: also capture the whole scrolled length)
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import puppeteer from 'puppeteer-core';

const args = process.argv.slice(2);
function arg(name, fallback) {
  const index = args.indexOf(`--${name}`);
  if (index >= 0 && args[index + 1] && !args[index + 1].startsWith('--')) return args[index + 1];
  return fallback;
}

const appBase = arg('app', 'http://127.0.0.1:5173').replace(/\/+$/, '');
const landingBase = arg('landing', 'http://127.0.0.1:5174').replace(/\/+$/, '');
const out = path.resolve(arg('out', 'ui-review'));
const only = arg('only', '');
const filter = arg('filter', '');
const widths = arg('widths', '390,768,1440').split(',').map(Number);
const tall = args.includes('--tall');

/** The app shell scrolls inside <main>; un-pin it so a full-page capture shows the whole screen. */
async function unpin(tab) {
  await tab.addStyleTag({
    content:
      'html,body,#root{height:auto!important;overflow:visible!important}' +
      '.app{height:auto!important;min-height:100vh;overflow:visible!important}' +
      '.app-main{overflow:visible!important}',
  });
  await sleep(300);
}
const HEIGHT = { 390: 844, 768: 1024, 1440: 900, 1280: 800, 320: 640 };
const executablePath = process.env.CHROME_PATH ?? ['/usr/bin/google-chrome', '/usr/bin/chromium-browser'].find((p) => fs.existsSync(p));
fs.mkdirSync(out, { recursive: true });

const browser = await puppeteer.launch({ executablePath, headless: 'new', args: ['--no-sandbox', '--hide-scrollbars'] });
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const shots = [];

async function page(width, { theme = 'dark', mobile = width < 700 } = {}) {
  const tab = await browser.newPage();
  await tab.setViewport({ width, height: HEIGHT[width] ?? 900, deviceScaleFactor: 1, isMobile: mobile, hasTouch: mobile });
  await tab.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: theme }]);
  await tab.evaluateOnNewDocument((t) => {
    try {
      localStorage.setItem('remotif.theme.v1', t);
    } catch {}
  }, theme);
  return tab;
}

async function shot(tab, name, { fullPage = false } = {}) {
  const file = path.join(out, `${name}.png`);
  await tab.screenshot({ path: file, fullPage });
  const overflow = await tab.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  shots.push({ name, overflow });
  console.log(`${name}${overflow > 0 ? `  OVERFLOW ${overflow}px` : ''}`);
}

const APP = [
  { name: 'connect', scenario: 'connect', hash: '' },
  { name: 'home', scenario: 'bridge', hash: '#home' },
  { name: 'designs', scenario: 'bridge', hash: '#designs' },
  { name: 'design-editor', scenario: 'bridge', hash: '#design-editor' },
  { name: 'remote', scenario: 'bridge', hash: '#remote' },
  { name: 'motif', scenario: 'bridge', hash: '#motif' },
  { name: 'more', scenario: 'bridge', hash: '#more' },
  { name: 'settings', scenario: 'bridge', hash: '#settings' },
  { name: 'cleanup', scenario: 'bridge', hash: '#cleanup' },
  { name: 'library', scenario: 'bridge', hash: '#library' },
  { name: 'routines', scenario: 'bridge', hash: '#routines' },
  { name: 'home-layout', scenario: 'bridge', hash: '#home-layout' },
  { name: 'direct-home', scenario: 'companion', hash: '#home' },
  { name: 'direct-designs', scenario: 'companion', hash: '#designs' },
  { name: 'notv-home', scenario: 'notv', hash: '#home' },
  { name: 'error-designs', scenario: 'error', hash: '#designs' },
];

if (only !== 'landing') {
  for (const width of widths) {
    for (const item of APP) {
      if (filter && !item.name.includes(filter)) continue;
      const tab = await page(width);
      await tab.goto(`${appBase}/?demo=${item.scenario}${item.hash}`, { waitUntil: 'networkidle2' });
      await sleep(1400);
      await shot(tab, `app-${item.name}-${width}`);
      if (tall) {
        await unpin(tab);
        await shot(tab, `app-${item.name}-${width}-full`, { fullPage: true });
      }
      await tab.close();
    }
    // Light theme, the two core screens.
    for (const item of APP.filter((entry) => ['home', 'designs'].includes(entry.name))) {
      if (filter && !item.name.includes(filter)) continue;
      const tab = await page(width, { theme: 'light' });
      await tab.goto(`${appBase}/?demo=${item.scenario}${item.hash}`, { waitUntil: 'networkidle2' });
      await sleep(1400);
      await shot(tab, `app-${item.name}-light-${width}`);
      await tab.close();
    }
  }
}

/** Interaction states that a URL alone cannot reach: sheets, the apply result and inline errors. */
async function clickText(tab, text) {
  const found = await tab.evaluate((label) => {
    const button = [...document.querySelectorAll('button')].find((node) => node.textContent.trim().includes(label));
    button?.click();
    return Boolean(button);
  }, text);
  if (!found) console.log(`  (no button "${text}")`);
  await sleep(1000);
}

const FLOWS = [
  { name: 'flow-preview', url: '?demo=bridge#design-editor', steps: ['Preview for TV'] },
  { name: 'flow-applied', url: '?demo=bridge#design-editor', steps: ['Preview for TV', 'Apply to TV'], wait: 2500 },
  { name: 'flow-template', url: '?demo=bridge#designs', steps: ['Departures'] },
  { name: 'flow-undo', url: '?demo=bridge#designs', steps: ['Undo last apply'] },
  { name: 'flow-connect-error', url: '?demo=connect', steps: ['Pair with TV'] },
];

if (only !== 'landing' && !filter) {
  for (const width of widths) {
    for (const flow of FLOWS) {
      const tab = await page(width);
      await tab.goto(`${appBase}/${flow.url}`, { waitUntil: 'networkidle2' });
      await sleep(1200);
      for (const step of flow.steps) await clickText(tab, step);
      await sleep(flow.wait ?? 600);
      await shot(tab, `app-${flow.name}-${width}`);
      await tab.close();
    }
  }
}

if (only !== 'app') {
  for (const width of widths) {
    const tab = await page(width);
    await tab.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
    await tab.goto(`${landingBase}/`, { waitUntil: 'networkidle2' });
    await sleep(900);
    await shot(tab, `landing-first-${width}`);
    // Walk the page so lazy images load before the full-page capture.
    await tab.evaluate(async () => {
      for (let y = 0; y < document.body.scrollHeight; y += 600) {
        window.scrollTo(0, y);
        await new Promise((resolve) => setTimeout(resolve, 120));
      }
      window.scrollTo(0, 0);
    });
    await sleep(800);
    await shot(tab, `landing-full-${width}`, { fullPage: true });
    await tab.close();
  }
}

fs.writeFileSync(path.join(out, 'captures.json'), JSON.stringify(shots, null, 2));
await browser.close();
