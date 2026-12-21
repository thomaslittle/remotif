#!/usr/bin/env node
/**
 * Visual/native-shell smoke test for the Remotif phone web app.
 *
 * It drives installed Chrome through puppeteer-core (no browser download) and
 * checks every screen at phone sizes in dark and light themes. It also checks
 * the global chrome, independent panes, the remote sheet at 360x640, the Motif
 * model cache and the local design editor.
 *
 * Usage:
 *   npm run smoke -- --token <pair-token> [--base http://127.0.0.1:8791]
 *                       [--out <screenshot-dir>] [--only home,designs]
 *
 * The bridge must be serving the built web app and have a real TV selected.
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import puppeteer from 'puppeteer-core';

const SIZES = [
  { label: '320x640', width: 320, height: 640 },
  { label: '360x640', width: 360, height: 640 },
  { label: '390x844', width: 390, height: 844 },
  { label: '430x932', width: 430, height: 932 },
];

const THEMES = ['dark', 'light'];

const SCREENS = [
  { id: 'home', title: 'Home' },
  { id: 'remote', title: 'Remote' },
  { id: 'cleanup', title: 'Clean up' },
  { id: 'library', title: 'Library' },
  { id: 'designs', title: 'Designs' },
  { id: 'home-layout', title: 'Home layout' },
  { id: 'routines', title: 'Routines' },
  { id: 'motif', title: 'Motif' },
  { id: 'more', title: 'More' },
  { id: 'settings', title: 'Settings' },
];

const args = process.argv.slice(2);

function arg(name, fallback = undefined) {
  const index = args.indexOf(`--${name}`);
  if (index >= 0 && args[index + 1] && !args[index + 1].startsWith('--')) return args[index + 1];
  const equals = args.find((value) => value.startsWith(`--${name}=`));
  return equals ? equals.slice(name.length + 3) : fallback;
}

const baseUrl = (arg('base', process.env.REMOTIF_SMOKE_BASE ?? 'http://127.0.0.1:8791')).replace(/\/+$/, '');
const token = arg('token', process.env.REMOTIF_SMOKE_TOKEN ?? '');
const outDir = path.resolve(
  arg('out', process.env.REMOTIF_SMOKE_OUT ?? path.join(process.cwd(), 'smoke-output')),
);
const only = new Set(
  (arg('only', '') ?? '')
    .split(',')
    .map((value) => value.trim())
    .filter(Boolean),
);

if (!token) {
  console.error('Missing --token (or REMOTIF_SMOKE_TOKEN). Use the token shown by Remotif.');
  process.exit(2);
}

function chromePath() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
    '/ Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
  ].filter(Boolean);
  return candidates.find((candidate) => fs.existsSync(candidate));
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function apiModelTotal() {
  try {
    const response = await fetch(`${baseUrl}/api/v1/motif/models`, {
      headers: { 'x-remotif-token': token },
    });
    if (!response.ok) return null;
    const body = await response.json();
    return body?.providers?.reduce((total, provider) => total + provider.models.length, 0) ?? null;
  } catch {
    return null;
  }
}

async function closeAnySheet(page) {
  await page.keyboard.press('Escape').catch(() => {});
  await page.evaluate(() => {
    document.querySelector('.sheet-scrim')?.click();
  });
  await sleep(120);
}

async function dismissToasts(page) {
  await page.evaluate(() => {
    document.querySelectorAll('.toasts .toast').forEach((toast) => toast.click());
    document.querySelectorAll('[data-sonner-toast] [data-close-button]').forEach((button) => button.click());
  });
  await sleep(80);
}

async function setTheme(page, theme) {
  await page.evaluate((value) => {
    document.documentElement.dataset.theme = value;
  }, theme);
  await sleep(80);
}

async function go(page, screen) {
  await closeAnySheet(page);
  await page.evaluate((hash) => {
    window.location.hash = `#${hash}`;
  }, screen.id);
  await page.waitForFunction(
    (title) => document.querySelector('.app-chrome .chrome-title strong')?.textContent === title,
    { timeout: 15000 },
    screen.title,
  );
  await page.waitForSelector('.app-main .screen', { timeout: 15000 });
  if (['cleanup', 'library', 'designs', 'home-layout', 'routines'].includes(screen.id)) {
    await page.waitForFunction(
      () => !document.querySelector('.skeleton-row'),
      { timeout: 30000 },
    ).catch(() => {});
  }
  await page.evaluate(() => {
    const main = document.querySelector('.app-main');
    if (main) main.scrollTo({ top: 0, left: 0 });
  });
  // Let screen data settle. Slow bridge reads stay bounded; the app shows its
  // own skeleton rather than blocking the shell.
  await sleep(screen.id === 'motif' ? 2000 : 1200);
  await dismissToasts(page);
  await sleep(120);
}

async function shellState(page) {
  return page.evaluate(() => {
    const viewport = { width: window.innerWidth, height: window.innerHeight };
    const chrome = document.querySelector('.app-chrome');
    const remote = document.querySelector('button[aria-label="Open remote control"]');
    const tabbar = document.querySelector('.tabbar');
    const tab = document.querySelector('.tabbar .tab');
    const title = document.querySelector('.app-chrome .chrome-title strong')?.textContent ?? '';
    const main = document.querySelector('.app-main');
    const hitTest = (element) => {
      if (!element) return false;
      const rect = element.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return false;
      const x = Math.min(viewport.width - 1, Math.max(0, rect.left + rect.width / 2));
      const y = Math.min(viewport.height - 1, Math.max(0, rect.top + rect.height / 2));
      const hit = document.elementFromPoint(x, y);
      return Boolean(hit && (hit === element || element.contains(hit)));
    };
    const rect = (element) => {
      if (!element) return null;
      const box = element.getBoundingClientRect();
      return { top: box.top, bottom: box.bottom, left: box.left, right: box.right, width: box.width, height: box.height };
    };
    return {
      viewport,
      title,
      docScrollWidth: document.documentElement.scrollWidth,
      docScrollHeight: document.documentElement.scrollHeight,
      bodyScrollWidth: document.body.scrollWidth,
      bodyScrollHeight: document.body.scrollHeight,
      chrome: rect(chrome),
      tabbar: rect(tabbar),
      remote: rect(remote),
      remoteHit: hitTest(remote),
      tabHit: hitTest(tab),
      main: main
        ? {
            clientHeight: main.clientHeight,
            scrollHeight: main.scrollHeight,
            overflowY: getComputedStyle(main).overflowY,
          }
        : null,
    };
  });
}

function screenProblems(state, screen) {
  const problems = [];
  const { viewport } = state;
  if (!state.chrome) problems.push('top bar is missing');
  if (!state.tabbar) problems.push('bottom tab bar is missing');
  if (!state.main) problems.push('content pane is missing');
  if (state.title !== screen.title) problems.push(`top bar title is "${state.title}", expected "${screen.title}"`);
  if (state.docScrollWidth > viewport.width + 1) {
    problems.push(`horizontal overflow: document ${state.docScrollWidth}px > ${viewport.width}px`);
  }
  if (state.bodyScrollWidth > viewport.width + 1) {
    problems.push(`horizontal overflow: body ${state.bodyScrollWidth}px > ${viewport.width}px`);
  }
  if (state.docScrollHeight > viewport.height + 1) {
    problems.push(`body page scrolls: document ${state.docScrollHeight}px > ${viewport.height}px`);
  }
  if (state.bodyScrollHeight > viewport.height + 1) {
    problems.push(`body page scrolls: body ${state.bodyScrollHeight}px > ${viewport.height}px`);
  }
  if (state.main) {
    if (state.main.clientHeight <= 0) problems.push('content pane has no height');
    if (state.main.overflowY !== 'auto' && state.main.overflowY !== 'scroll') {
      problems.push(`content pane overflow-y is ${state.main.overflowY}`);
    }
  }
  if (!state.remote) problems.push('remote control button is missing');
  else if (!state.remoteHit) problems.push('remote control is not hit-testable');
  if (!state.tabbar) problems.push('tab bar is missing');
  else if (state.tabbar.bottom > viewport.height + 1 || state.tabbar.top < -1) {
    problems.push('tab bar is outside the viewport');
  } else if (!state.tabHit) {
    problems.push('tab bar is not hit-testable');
  }
  if (state.chrome && (state.chrome.top < -1 || state.chrome.bottom > viewport.height + 1)) {
    problems.push('top bar is outside the viewport');
  }
  return problems;
}

async function checkRemoteSheet(page, size) {
  await go(page, SCREENS[0]);
  await page.click('button[aria-label="Open remote control"]');
  await page.waitForSelector('.sheet.sheet-remote', { timeout: 5000 });
  // The drawer slides up over 320ms; measure once it has settled.
  await sleep(450);
  const state = await page.evaluate(() => {
    const sheet = document.querySelector('.sheet.sheet-remote');
    const body = document.querySelector('.sheet.sheet-remote .sheet-body');
    const labels = [...document.querySelectorAll('.sheet.sheet-remote button')]
      .map((button) => button.getAttribute('aria-label') ?? button.textContent?.trim())
      .filter(Boolean);
    const box = sheet?.getBoundingClientRect();
    return {
      viewport: { width: window.innerWidth, height: window.innerHeight },
      sheet: box ? { top: box.top, bottom: box.bottom, height: box.height } : null,
      body: body ? { client: body.clientHeight, scroll: body.scrollHeight, overflow: getComputedStyle(body).overflowY } : null,
      dpad: Boolean(document.querySelector('.sheet.sheet-remote .dpad')),
      labels,
      closeHit: (() => {
        const close = document.querySelector('.sheet.sheet-remote .sheet-head .icon-button');
        if (!close) return false;
        const rect = close.getBoundingClientRect();
        const hit = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);
        return Boolean(hit && (hit === close || close.contains(hit)));
      })(),
    };
  });
  const problems = [];
  if (!state.sheet) problems.push('remote sheet is missing');
  else if (state.sheet.top < -1 || state.sheet.bottom > state.viewport.height + 1) {
    problems.push(`remote sheet is outside the viewport (${JSON.stringify(state.sheet)})`);
  }
  if (state.body && state.body.scroll > state.body.client + 1) {
    problems.push(`remote sheet body scrolls (${state.body.scroll} > ${state.body.client})`);
  }
  if (!state.dpad) problems.push('remote sheet has no D-pad');
  for (const label of ['Up', 'Down', 'Left', 'Right', 'OK', 'Back', 'Home', 'Mute', 'Play or pause']) {
    if (!state.labels.includes(label)) problems.push(`remote sheet is missing "${label}"`);
  }
  if (!state.closeHit) problems.push('remote sheet close button is not hit-testable');
  await page.screenshot({ path: path.join(size.dir, 'remote-sheet.png') });
  await closeAnySheet(page);
  return {
    problems,
    note: state.sheet ? `sheet ${Math.round(state.sheet.height)}px in ${state.viewport.height}px` : 'no sheet',
  };
}

async function checkMotifCache(page, size, expectedModels) {
  await go(page, SCREENS.find((screen) => screen.id === 'motif'));
  await page.waitForFunction(
    () => Boolean(document.querySelector('.model-pill strong')) &&
      !document.querySelector('.model-pill strong')?.textContent?.includes('Finding models'),
    { timeout: 60000 },
  );
  const before = await page.evaluate(() => ({
    cached: Object.keys(localStorage).some((key) => key.includes('motif.models')),
    model: document.querySelector('.model-pill strong')?.textContent ?? null,
  }));

  const started = Date.now();
  await page.reload({ waitUntil: 'domcontentloaded' });
  await page.waitForSelector('.screen-motif', { timeout: 20000 });
  await setTheme(page, size.theme);
  const immediate = await page.evaluate(() => ({
    loading: Boolean(document.querySelector('.settings-inline-loading')),
    model: document.querySelector('.model-pill strong')?.textContent ?? null,
  }));
  const elapsed = Date.now() - started;

  await page.waitForFunction(
    () => Boolean(document.querySelector('.model-pill strong')) &&
      !document.querySelector('.model-pill strong')?.textContent?.includes('Finding models'),
    { timeout: 5000 },
  );
  await page.click('.model-pill');
  await page.waitForSelector('.sheet .model-row', { timeout: 10000 });
  await sleep(250);
  await dismissToasts(page);
  const picker = await page.evaluate(() => {
    const rows = [...document.querySelectorAll('.sheet .model-row')];
    return {
      rows: rows.length,
      disabled: rows.filter((row) => row.disabled).length,
      invisible: rows.filter((row) => row.getBoundingClientRect().height <= 0).length,
      groups: document.querySelectorAll('.sheet .provider-group').length,
      bodyScrolls: (() => {
        const body = document.querySelector('.sheet .sheet-body');
        return body ? body.scrollHeight > body.clientHeight : null;
      })(),
    };
  });
  await page.screenshot({ path: path.join(size.dir, 'motif-model-picker.png') });

  const problems = [];
  if (!before.cached) problems.push('model catalog was not written to localStorage');
  if (immediate.loading) problems.push('blocking model spinner is visible immediately after reload');
  if (immediate.model?.includes('Finding models')) problems.push('model bar still says "Finding models" after reload');
  if (picker.rows === 0) problems.push('model picker shows no rows');
  if (expectedModels !== null && picker.rows !== expectedModels) {
    problems.push(`model picker shows ${picker.rows} rows, bridge reported ${expectedModels}`);
  }
  if (picker.disabled > 0) problems.push(`${picker.disabled} model rows are disabled`);
  if (picker.invisible > 0) problems.push(`${picker.invisible} model rows have no layout box`);
  if (!picker.bodyScrolls) problems.push('model picker does not scroll inside the sheet');
  await closeAnySheet(page);

  return {
    problems,
    note: `${picker.rows} models, ${picker.groups} providers${expectedModels !== null ? ` (bridge ${expectedModels})` : ''}; cache shown in ${elapsed}ms; initial model "${immediate.model ?? ''}"`,
  };
}

async function checkConnect(browser, size) {
  const context = await browser.createBrowserContext();
  const page = await context.newPage();
  await page.setViewport({
    width: size.width,
    height: size.height,
    deviceScaleFactor: 2,
    isMobile: true,
    hasTouch: true,
  });
  const dir = path.join(outDir, size.label, size.theme);
  fs.mkdirSync(dir, { recursive: true });
  try {
    await page.goto(`${baseUrl}/`, { waitUntil: 'networkidle2', timeout: 30000 });
    await page.waitForSelector('.connect', { timeout: 15000 });
    await setTheme(page, size.theme);
    await sleep(400);
    const state = await page.evaluate(() => ({
      viewport: { width: window.innerWidth, height: window.innerHeight },
      connect: Boolean(document.querySelector('.connect')),
      docScrollWidth: document.documentElement.scrollWidth,
      bodyScrollWidth: document.body.scrollWidth,
      docScrollHeight: document.documentElement.scrollHeight,
      bodyScrollHeight: document.body.scrollHeight,
      form: Boolean(document.querySelector('.connect-form')),
      connectScrollable: (() => {
        const node = document.querySelector('.connect');
        return node ? node.scrollHeight > node.clientHeight : null;
      })(),
    }));
    const problems = [];
    if (!state.connect) problems.push('connect screen is missing');
    if (!state.form) problems.push('connect form is missing');
    if (state.docScrollWidth > state.viewport.width + 1) problems.push('connect screen has horizontal overflow');
    if (state.bodyScrollWidth > state.viewport.width + 1) problems.push('connect body has horizontal overflow');
    if (state.docScrollHeight > state.viewport.height + 1) problems.push('connect document scrolls vertically');
    if (state.bodyScrollHeight > state.viewport.height + 1) problems.push('connect body scrolls vertically');
    await page.screenshot({ path: path.join(dir, 'connect.png') });
    return { problems, note: state.connectScrollable ? 'content scrolls inside .connect' : 'content fits' };
  } finally {
    await context.close();
  }
}

async function checkDesignEditorFlow(page, dir) {
  const problems = [];
  const setInput = async (selector, value, tag = 'input') => {
    await page.evaluate(
      ({ selector, value, tag }) => {
        const element = document.querySelector(selector);
        if (!element) return;
        const prototype = tag === 'textarea' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(prototype, 'value')?.set;
        setter?.call(element, value);
        element.dispatchEvent(new Event('input', { bubbles: true }));
      },
      { selector, value, tag },
    );
    await sleep(120);
  };
  const clickText = async (selector, text) => {
    return page.evaluate(
      ({ selector, text }) => {
        const button = [...document.querySelectorAll(selector)].find((node) =>
          (node.textContent ?? '').includes(text),
        );
        button?.click();
        return Boolean(button);
      },
      { selector, text },
    );
  };
  // Radix tabs activate on pointer-down, so a synthetic `.click()` is not
  // enough. Click the real trigger with the mouse.
  const clickTab = async (text) => {
    const point = await page.evaluate((label) => {
      const tab = [...document.querySelectorAll('.editor-tabs button')].find((node) =>
        (node.textContent ?? '').includes(label),
      );
      if (!tab) return null;
      tab.scrollIntoView({ block: 'center' });
      const box = tab.getBoundingClientRect();
      return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }, text);
    if (!point) return false;
    await page.mouse.click(point.x, point.y);
    return true;
  };

  const controls = await page.evaluate(() => ({
    colorInputs: document.querySelectorAll('.editor-color').length,
    fontRows: document.querySelectorAll('.editor-font').length,
    widgetRows: document.querySelectorAll('.editor-widget').length,
    widgetActions: document.querySelectorAll('.editor-widget-actions button').length,
    addSelect: Boolean(document.querySelector('[data-testid="add-widget"]')),
    rawTab: Boolean([...document.querySelectorAll('.editor-tabs button')].find((node) => node.textContent?.includes('Raw JSON'))),
  }));
  if (controls.colorInputs < 4) problems.push('editor exposes fewer than four theme colors');
  if (controls.fontRows < 1) problems.push('editor exposes no font rows');
  if (controls.widgetRows < 1) problems.push('editor exposes no widget rows');
  if (controls.widgetActions < 4) problems.push('editor widget controls are incomplete');
  if (!controls.addSelect) problems.push('editor has no add-widget control');

  const clickWidgetAction = async (index, label) => {
    return page.evaluate(
      ({ index, label }) => {
        const row = document.querySelectorAll('.editor-widget')[index];
        const button = row
          ? [...row.querySelectorAll('.editor-widget-actions button')].find((node) =>
              (node.textContent ?? '').includes(label),
            )
          : null;
        button?.click();
        return Boolean(button);
      },
      { index, label },
    );
  };

  if (controls.widgetRows >= 2) {
    const before = await page.evaluate(() =>
      [...document.querySelectorAll('.editor-widget em')].map((node) => node.textContent ?? ''),
    );
    await clickWidgetAction(1, 'Up');
    await sleep(200);
    const after = await page.evaluate(() =>
      [...document.querySelectorAll('.editor-widget em')].map((node) => node.textContent ?? ''),
    );
    if (before[1] && after[0] !== before[1]) problems.push('widget reorder did not move the second widget up');

    const hidden = await clickWidgetAction(0, 'Hide');
    if (!hidden) problems.push('widget Hide action is missing');
    await sleep(150);
    const hiddenText = await page.evaluate(() => document.querySelector('.editor-widget em')?.textContent ?? '');
    if (!hiddenText.includes('hidden')) problems.push('widget Hide did not mark the row hidden');
    await clickWidgetAction(0, 'Show');
    await sleep(150);
    const shownText = await page.evaluate(() => document.querySelector('.editor-widget em')?.textContent ?? '');
    if (shownText.includes('hidden')) problems.push('widget Show did not restore the row');
  }

  await page.click('[data-testid="add-widget"]');
  await page.waitForSelector('[data-slot="select-item"]', { timeout: 5000 });
  await sleep(200);
  const dateItem = await page.evaluate(() => {
    const item = [...document.querySelectorAll('[data-slot="select-item"]')].find(
      (node) => node.textContent?.trim() === 'date',
    );
    if (!item) return null;
    item.scrollIntoView({ block: 'nearest' });
    const box = item.getBoundingClientRect();
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  });
  if (!dateItem) problems.push('Add-widget menu has no date option');
  else await page.mouse.click(dateItem.x, dateItem.y);
  await sleep(250);
  const addedCount = await page.evaluate(() => document.querySelectorAll('.editor-widget').length);
  if (addedCount !== controls.widgetRows + 1) problems.push('Add widget did not add a row');
  if (addedCount > 0) {
    await clickWidgetAction(addedCount - 1, 'Remove');
    await sleep(200);
    const removedCount = await page.evaluate(() => document.querySelectorAll('.editor-widget').length);
    if (removedCount !== controls.widgetRows) problems.push('Remove widget did not remove the row');
  }

  // Raw JSON validation is local and immediate; the TV validates again on Apply.
  await clickTab('Raw JSON');
  await page.waitForSelector('.editor-json-input', { timeout: 5000 });
  await setInput('.editor-json-input', '{"schemaVersion":1,"surfaces":', 'textarea');
  await clickText('.editor-actions button', 'Apply JSON');
  await page.waitForSelector('.editor-error', { timeout: 5000 }).catch(() => {});
  const invalidMessage = await page.evaluate(() => document.querySelector('.editor-error')?.textContent ?? '');
  if (!invalidMessage.includes('JSON')) problems.push('raw JSON validation did not report malformed JSON');
  await clickText('.editor-actions button', 'Revert');
  await clickTab('Visual');
  await sleep(200);

  // Rename, save locally, and confirm the custom card exists.
  await setInput('#editor-name', 'QA Custom');
  const saved = await clickText('.editor-head-actions button', 'Save');
  if (!saved) problems.push('editor Save button is missing');
  await sleep(500);
  const toast = await page.evaluate(() => document.body.innerText);
  if (!toast.includes('Design saved on this phone')) problems.push('editor did not confirm a local save');

  await page.evaluate(() => {
    window.location.hash = '#designs';
  });
  await page.waitForFunction(
    () => document.querySelector('.chrome-title strong')?.textContent === 'Designs',
    { timeout: 10000 },
  );
  await page.waitForSelector('.custom-design', { timeout: 10000 });
  await sleep(300);
  const custom = await page.evaluate(() => ({
    cards: document.querySelectorAll('.custom-design').length,
    text: document.querySelector('.custom-design')?.textContent ?? '',
  }));
  if (custom.cards < 1) problems.push('saved custom design is missing from Designs');
  if (!custom.text.includes('QA Custom')) problems.push('custom card does not show the edited name');
  await page.waitForFunction(() => !document.querySelector('[data-sonner-toast]'), { timeout: 6000 }).catch(() => {});
  await page.evaluate(() => {
    document.querySelector('.custom-design')?.scrollIntoView({ block: 'center' });
  });
  await sleep(300);
  await page.screenshot({ path: path.join(dir, 'designs-custom.png') });

  // Duplicate and delete both round-trip through the editor and the local list.
  const duplicated = await clickText('.custom-design-actions button', 'Duplicate');
  if (!duplicated) problems.push('custom design Duplicate action is missing');
  await page.waitForSelector('.screen-editor', { timeout: 10000 }).catch(() => {});
  await sleep(300);
  await clickText('.editor-head-actions button', 'Save');
  await sleep(400);
  await page.evaluate(() => { window.location.hash = '#designs'; });
  await page.waitForFunction(
    () => document.querySelector('.chrome-title strong')?.textContent === 'Designs',
    { timeout: 10000 },
  );
  await page.waitForSelector('.custom-design', { timeout: 10000 });
  const duplicateCount = await page.evaluate(() => document.querySelectorAll('.custom-design').length);
  if (duplicateCount < 2) problems.push('Duplicate did not add a second local design');

  const deleted = await clickText('.custom-design-actions button', 'Delete');
  if (!deleted) problems.push('custom design Delete action is missing');
  await page.waitForSelector('.sheet', { timeout: 5000 }).catch(() => {});
  await clickText('.sheet-footer button', 'Delete');
  await sleep(500);
  const afterDelete = await page.evaluate(() => document.querySelectorAll('.custom-design').length);
  if (afterDelete >= duplicateCount) problems.push('Delete did not remove a local design');

  const edited = await clickText('.custom-design-actions button', 'Edit');
  if (!edited) problems.push('custom design Edit action is missing');
  await page.waitForSelector('.screen-editor', { timeout: 10000 }).catch(() => {});
  await sleep(400);
  const editorName = await page.evaluate(() => document.querySelector('#editor-name')?.value ?? '');
  if (editorName !== 'QA Custom') problems.push(`Edit opened with name "${editorName}"`);

  return { problems, note: `${controls.colorInputs} colors, ${controls.fontRows} fonts, ${controls.widgetRows} widgets` };
}

async function run() {
  const executablePath = chromePath();
  if (!executablePath) {
    console.error('Chrome was not found. Set CHROME_PATH to a Chrome or Chromium executable.');
    process.exit(2);
  }
  fs.mkdirSync(outDir, { recursive: true });
  const expectedModels = await apiModelTotal();
  const browser = await puppeteer.launch({
    executablePath,
    headless: 'new',
    args: ['--no-sandbox', '--disable-gpu', '--force-device-scale-factor=2', '--hide-scrollbars'],
  });
  const results = [];
  let failed = 0;

  try {
    for (const size of SIZES) {
      for (const theme of THEMES) {
        const dir = path.join(outDir, size.label, theme);
        fs.mkdirSync(dir, { recursive: true });
        const runSize = { ...size, theme, dir };
        const page = await browser.newPage();
        await page.setViewport({
          width: size.width,
          height: size.height,
          deviceScaleFactor: 2,
          isMobile: true,
          hasTouch: true,
        });
        page.setDefaultTimeout(20000);
        const pageErrors = [];
        page.on('pageerror', (error) => pageErrors.push(String(error)));
        await page.goto(`${baseUrl}/#token=${encodeURIComponent(token)}`, {
          waitUntil: 'networkidle2',
          timeout: 45000,
        });
        await page.waitForSelector('.app-chrome', { timeout: 30000 });
        await setTheme(page, theme);
        await page.evaluate(() => {
          for (const key of Object.keys(localStorage)) {
            if (key.startsWith('remotif.designs.custom.v1:') || key.startsWith('remotif.designs.draft.v1')) {
              localStorage.removeItem(key);
            }
          }
        });

        if (!only.size || only.has('connect') || only.has(size.label)) {
          const connect = await checkConnect(browser, runSize);
          results.push({ screen: 'Connect', size: size.label, theme, ...connect });
          if (connect.problems.length) failed += 1;
        }

        for (const screen of SCREENS) {
          if (only.size && !only.has(screen.id) && !only.has(size.label)) continue;
          await go(page, screen);
          const state = await shellState(page);
          const problems = screenProblems(state, screen);
          if (screen.id === 'designs') {
            // A dedicated Designs+editor pair is checked below, after the plain
            // Designs screenshot.
            await page.waitForFunction(
              () => [...document.querySelectorAll('button')].some((button) =>
                /Customize active|New design/.test(button.textContent ?? ''),
              ),
              { timeout: 15000 },
            ).catch(() => {});
            const hasEditorButton = await page.evaluate(() =>
              [...document.querySelectorAll('button')].some((button) =>
                /Customize active|New design/.test(button.textContent ?? ''),
              ),
            );
            if (!hasEditorButton) problems.push('Designs has no Customize/New design entry point');
          }
          await page.screenshot({ path: path.join(dir, `${screen.id}.png`) });
          results.push({
            screen: screen.title,
            size: size.label,
            theme,
            problems,
            note: state.main
              ? `pane ${state.main.clientHeight}px, content ${state.main.scrollHeight}px`
              : '',
          });
          if (problems.length) failed += 1;

          if (screen.id === 'designs') {
            const opened = await page.evaluate(() => {
              const buttons = [...document.querySelectorAll('button')];
              const button =
                buttons.find((node) => node.textContent?.includes('Customize active')) ??
                buttons.find((node) => node.textContent?.includes('New design'));
              button?.click();
              return Boolean(button);
            });
            if (!opened) {
              results.push({ screen: 'Design editor', size: size.label, theme, problems: ['editor entry point could not be clicked'], note: '' });
              failed += 1;
            } else {
              try {
                await page.waitForSelector('.screen-editor', { timeout: 10000 });
                await sleep(500);
                const editorState = await page.evaluate(() => ({
                  viewport: { width: window.innerWidth, height: window.innerHeight },
                  docScrollWidth: document.documentElement.scrollWidth,
                  docScrollHeight: document.documentElement.scrollHeight,
                  bodyScrollHeight: document.body.scrollHeight,
                  title: document.querySelector('.app-chrome .chrome-title strong')?.textContent ?? '',
                  visual: Boolean(document.querySelector('.editor-preview')),
                  rawTab: Boolean([...document.querySelectorAll('.editor-tabs button')].find((node) => node.textContent?.includes('Raw JSON'))),
                  cards: document.querySelectorAll('.editor-card').length,
                  mainScrollable: (() => {
                    const main = document.querySelector('.app-main');
                    return main ? main.scrollHeight > main.clientHeight : null;
                  })(),
                }));
                const problems = [];
                if (editorState.title !== 'Design editor') problems.push(`editor title is "${editorState.title}"`);
                if (!editorState.visual) problems.push('editor live preview is missing');
                if (!editorState.rawTab) problems.push('editor raw JSON tab is missing');
                if (editorState.cards < 4) problems.push(`only ${editorState.cards} structured editor cards`);
                if (editorState.docScrollWidth > editorState.viewport.width + 1) problems.push('editor has horizontal overflow');
                if (editorState.docScrollHeight > editorState.viewport.height + 1) problems.push('editor document scrolls');
                if (editorState.bodyScrollHeight > editorState.viewport.height + 1) problems.push('editor body scrolls');
                if (editorState.mainScrollable === false) problems.push('editor pane does not scroll its long form');
                await page.screenshot({ path: path.join(dir, 'design-editor.png') });
                results.push({ screen: 'Design editor', size: size.label, theme, problems, note: `${editorState.cards} cards` });
                if (problems.length) failed += 1;

                if (size.label === '360x640' && theme === 'dark') {
                  const flow = await checkDesignEditorFlow(page, dir);
                  results.push({ screen: 'Design editing flow', size: size.label, theme, ...flow });
                  if (flow.problems.length) failed += 1;
                }
              } catch (problem) {
                results.push({ screen: 'Design editor', size: size.label, theme, problems: [`editor did not open: ${problem}`], note: '' });
                failed += 1;
              }
              await go(page, SCREENS.find((item) => item.id === 'designs'));
            }
          }
        }

        if (size.label === '360x640' && theme === 'dark') {
          const remote = await checkRemoteSheet(page, runSize);
          results.push({ screen: 'Remote sheet', size: size.label, theme, ...remote });
          if (remote.problems.length) failed += 1;

          if (!only.size || only.has('motif') || only.has(size.label)) {
            const cache = await checkMotifCache(page, runSize, expectedModels);
            results.push({ screen: 'Motif cache', size: size.label, theme, ...cache });
            if (cache.problems.length) failed += 1;
          }
        }

        if (pageErrors.length) {
          results.push({
            screen: 'Page errors',
            size: size.label,
            theme,
            problems: pageErrors,
            note: '',
          });
          failed += 1;
        }
        await page.close();
      }
    }
  } finally {
    await browser.close();
  }

  const byScreen = new Map();
  for (const result of results) {
    const entry = byScreen.get(result.screen) ?? { pass: 0, fail: 0, problems: [] };
    if (result.problems.length) {
      entry.fail += 1;
      entry.problems.push(`${result.size}/${result.theme}: ${result.problems.join('; ')}`);
    } else {
      entry.pass += 1;
    }
    byScreen.set(result.screen, entry);
  }

  const report = {
    baseUrl,
    generatedAt: new Date().toISOString(),
    expectedModels,
    outDir,
    totals: { checks: results.length, failed, passed: results.length - failed },
    screens: Object.fromEntries(byScreen),
    results,
  };
  fs.writeFileSync(path.join(outDir, 'qa-report.json'), JSON.stringify(report, null, 2));

  const lines = [
    '# Remotif phone web visual QA',
    '',
    `- Bridge: \`${baseUrl}\``,
    `- Viewports: ${SIZES.map((size) => size.label).join(', ')}`,
    `- Themes: ${THEMES.join(', ')}`,
    `- Bridge model count: ${expectedModels ?? 'unknown'}`,
    `- Checks: ${results.length}, failed: ${failed}`,
    '',
    '| Screen | Pass | Fail | Detail |',
    '| --- | ---: | ---: | --- |',
  ];
  for (const [screen, entry] of byScreen) {
    lines.push(
      `| ${screen} | ${entry.pass} | ${entry.fail} | ${entry.problems.length ? entry.problems.join('<br>') : 'Clean'} |`,
    );
  }
  lines.push('', `Screenshots: \`${outDir}\``);
  fs.writeFileSync(path.join(outDir, 'qa-report.md'), `${lines.join('\n')}\n`);

  console.log(`Checks: ${results.length} · failed: ${failed}`);
  for (const [screen, entry] of byScreen) {
    console.log(`${entry.fail ? 'FAIL' : 'PASS'}  ${screen} (${entry.pass} pass, ${entry.fail} fail)`);
    for (const problem of entry.problems) console.log(`      ${problem}`);
  }
  console.log(`Screenshots and report: ${outDir}`);
  process.exitCode = failed ? 1 : 0;
}

run().catch((error) => {
  console.error(error);
  process.exit(1);
});
