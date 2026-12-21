#!/usr/bin/env node
/**
 * Motif design dock check.
 *
 * Drives the global Motif composer (top bar / Ctrl+J) against a real bridge and TV:
 *   1. opens it from a non-Motif screen and asserts the active design context,
 *   2. asserts the two explicit intents and their one-line explanations,
 *   3. drafts an edit, asserts a real before/after preview and a change list, applies and undoes,
 *   4. drafts a new dashboard, applies it, asserts it lands in Designs, then undoes.
 *
 * This makes real model turns and real TV writes, then restores the previous design. It is a
 * manual verification tool, not part of `npm run smoke`.
 *
 * Usage:
 *   node scripts/motif-dock-check.mjs --token <pair-token> [--base http://127.0.0.1:8792]
 *        [--out <screenshot-dir>] [--edit "<prompt>"] [--create "<prompt>"]
 */

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import puppeteer from 'puppeteer-core';

const args = process.argv.slice(2);
function arg(name, fallback = undefined) {
  const index = args.indexOf(`--${name}`);
  if (index >= 0 && args[index + 1] && !args[index + 1].startsWith('--')) return args[index + 1];
  const equals = args.find((value) => value.startsWith(`--${name}=`));
  return equals ? equals.slice(name.length + 3) : fallback;
}

const baseUrl = (arg('base', 'http://127.0.0.1:8792')).replace(/\/+$/, '');
const token = arg('token', '');
const outDir = path.resolve(arg('out', path.join(process.cwd(), 'motif-dock-output')));
const editPrompt = arg('edit', 'make the clock larger and the accent teal');
const createPrompt = arg('create', 'build a warm minimal dashboard with a big clock and my apps');

if (!token) {
  console.error('Missing --token. Use the token shown by Remotif.');
  process.exit(2);
}

function chromePath() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
  ].filter(Boolean);
  return candidates.find((candidate) => fs.existsSync(candidate));
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const problems = [];

function check(condition, message) {
  if (!condition) problems.push(message);
}

async function typeInto(page, selector, value) {
  await page.click(selector, { clickCount: 3 });
  await page.keyboard.press('Backspace');
  await page.type(selector, value, { delay: 2 });
  await sleep(150);
}

async function waitForDraftEnabled(page) {
  await page.waitForFunction(
    () => {
      const button = document.querySelector('.motif-dock-generate');
      return Boolean(button && !button.disabled);
    },
    { timeout: 30000 },
  );
}

async function clickText(page, selector, text) {
  return page.evaluate(
    ({ selector, text }) => {
      const node = [...document.querySelectorAll(selector)].find((candidate) =>
        (candidate.textContent ?? '').includes(text),
      );
      node?.click();
      return Boolean(node);
    },
    { selector, text },
  );
}

async function run() {
  const executablePath = chromePath();
  if (!executablePath) {
    console.error('Chrome was not found. Set CHROME_PATH.');
    process.exit(2);
  }
  fs.mkdirSync(outDir, { recursive: true });
  const browser = await puppeteer.launch({
    executablePath,
    headless: 'new',
    args: ['--no-sandbox', '--disable-gpu', '--force-device-scale-factor=2', '--hide-scrollbars'],
  });
  const page = await browser.newPage();
  await page.setViewport({ width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
  page.setDefaultTimeout(30000);
  const pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(String(error)));

  try {
    await page.goto(`${baseUrl}/#token=${encodeURIComponent(token)}`, {
      waitUntil: 'networkidle2',
      timeout: 45000,
    });
    await page.waitForSelector('.app-chrome', { timeout: 30000 });

    // Open the dock from a screen that is not Motif.
    await page.evaluate(() => {
      window.location.hash = '#home';
    });
    await page.waitForFunction(
      () => document.querySelector('.app-chrome .chrome-title strong')?.textContent === 'Home',
      { timeout: 15000 },
    );
    const motifButton = await page.$('button[aria-label="Open Motif design composer"]');
    check(Boolean(motifButton), 'top bar has no Motif composer button');
    await motifButton.click();
    await page.waitForSelector('.sheet-motif-dock', { timeout: 10000 });
    await page.waitForFunction(
      () => !document.querySelector('.motif-dock-context strong')?.textContent?.includes('Reading the active design'),
      { timeout: 60000 },
    );
    await sleep(600);

    const contextText = await page.evaluate(
      () => document.querySelector('.motif-dock-context strong')?.textContent ?? '',
    );
    check(/Editing:/.test(contextText), `dock context did not name the active design: "${contextText}"`);
    const segments = await page.evaluate(() =>
      [...document.querySelectorAll('.segmented .segment')].map((node) => node.textContent?.trim() ?? ''),
    );
    check(segments.includes('Edit this design'), `missing edit intent (saw ${segments.join(' / ')})`);
    check(segments.includes('Create a new dashboard'), `missing create intent (saw ${segments.join(' / ')})`);
    const modeNote = await page.evaluate(
      () => document.querySelector('.motif-dock-mode-note')?.textContent ?? '',
    );
    check(modeNote.length > 20, 'the selected intent has no explanation');
    await page.screenshot({ path: path.join(outDir, 'dock-open.png') });

    // --- Edit intent ---------------------------------------------------------------------
    await clickText(page, '.segmented .segment', 'Edit this design');
    await page.waitForFunction(
      () => Boolean(document.querySelector('.motif-dock-model select')?.value),
      { timeout: 180000 },
    );
    console.log('model ready');
    await sleep(300);
    await typeInto(page, '.motif-dock .motif-input', editPrompt);
    await waitForDraftEnabled(page);
    await page.screenshot({ path: path.join(outDir, 'dock-edit-ready.png') });
    const started = await clickText(page, '.motif-dock-generate', 'Draft');
    console.log(`draft clicked: ${started}`);
    check(started, 'the Draft button could not be clicked');
    await page.waitForSelector('.motif-dock-result', { timeout: 300000 });
    console.log('edit result shown');
    await sleep(800);
    const edit = await page.evaluate(() => ({
      minis: document.querySelectorAll('.design-beforeafter .design-thumb').length,
      captions: [...document.querySelectorAll('.design-beforeafter figcaption')].map(
        (node) => node.textContent ?? '',
      ),
      notes: [...document.querySelectorAll('.motif-dock-diff li')].map((node) => node.textContent ?? ''),
      summary: document.querySelector('.motif-dock-summary')?.textContent ?? '',
      canApply: [...document.querySelectorAll('.motif-dock-actions button')].some((button) =>
        /Apply to TV/.test(button.textContent ?? ''),
      ),
    }));
    check(edit.minis === 2, `expected a before and an after miniature, saw ${edit.minis}`);
    check(edit.captions.some((line) => line.includes('Before')), 'before caption is missing');
    check(edit.captions.some((line) => line.includes('After')), 'after caption is missing');
    check(edit.notes.length > 0, 'edit preview listed no changed fields');
    check(edit.canApply, 'edit preview has no Apply to TV button');
    await page.screenshot({ path: path.join(outDir, 'dock-edit-beforeafter.png') });

    await clickText(page, '.motif-dock-actions button', 'Apply to TV');
    await page.waitForFunction(
      () => /Applied and verified/.test(document.body.innerText),
      { timeout: 240000 },
    );
    await sleep(600);
    await page.screenshot({ path: path.join(outDir, 'dock-edit-applied.png') });

    await page.waitForFunction(
      () => {
        const button = [...document.querySelectorAll('.motif-dock-actions button')].find((node) =>
          /Undo on TV/.test(node.textContent ?? ''),
        );
        return Boolean(button && !button.disabled);
      },
      { timeout: 240000 },
    );
    await clickText(page, '.motif-dock-actions button', 'Undo on TV');
    await page.waitForFunction(
      () => !/Applied and verified/.test(document.body.innerText),
      { timeout: 240000 },
    );
    await sleep(600);

    // --- Create intent -------------------------------------------------------------------
    await clickText(page, '.segmented .segment', 'Create a new dashboard');
    await sleep(300);
    const createNote = await page.evaluate(
      () => document.querySelector('.motif-dock-mode-note')?.textContent ?? '',
    );
    check(createNote !== modeNote, 'switching intent did not change the explanation');
    await typeInto(page, '.motif-dock .motif-input', createPrompt);
    await waitForDraftEnabled(page);
    await clickText(page, '.motif-dock-generate', 'Draft');
    console.log('create draft clicked');
    await page.waitForSelector('.motif-dock-result', { timeout: 300000 });
    console.log('create result shown');
    await sleep(800);
    const create = await page.evaluate(() => ({
      minis: document.querySelectorAll('.design-beforeafter .design-thumb').length,
      canSaveApply: [...document.querySelectorAll('.motif-dock-actions button')].some((button) =>
        /Save & apply/.test(button.textContent ?? ''),
      ),
      after: document.querySelectorAll('.design-beforeafter figcaption')[1]?.textContent ?? '',
    }));
    check(create.minis === 2, `create preview should show classic Home → new design, saw ${create.minis}`);
    check(create.canSaveApply, 'create preview has no Save & apply button');
    await page.screenshot({ path: path.join(outDir, 'dock-create-beforeafter.png') });

    await clickText(page, '.motif-dock-actions button', 'Save & apply');
    await page.waitForFunction(
      () => /Applied and verified/.test(document.body.innerText),
      { timeout: 240000 },
    );
    await sleep(800);
    const saved = await page.evaluate(() => {
      const key = Object.keys(localStorage).find((name) => name.startsWith('remotif.designs.custom.v1:'));
      const list = key ? JSON.parse(localStorage.getItem(key) ?? '[]') : [];
      return list.map((item) => item.name);
    });
    check(saved.length > 0, 'the created dashboard was not saved in Designs');
    await page.screenshot({ path: path.join(outDir, 'dock-create-applied.png') });

    // Restore the TV immediately, then show the saved design in Designs.
    await page.waitForFunction(
      () => {
        const button = [...document.querySelectorAll('.motif-dock-actions button')].find((node) =>
          /Undo on TV/.test(node.textContent ?? ''),
        );
        return Boolean(button && !button.disabled);
      },
      { timeout: 240000 },
    );
    await clickText(page, '.motif-dock-actions button', 'Undo on TV');
    await page.waitForFunction(
      () => !/Applied and verified/.test(document.body.innerText),
      { timeout: 240000 },
    );
    await sleep(800);

    await page.evaluate(() => {
      document.querySelector('.sheet-scrim')?.click();
    });
    await sleep(300);
    await page.evaluate(() => {
      window.location.hash = '#designs';
    });
    await page.waitForSelector('.custom-design', { timeout: 20000 });
    await sleep(600);
    await page.screenshot({ path: path.join(outDir, 'designs-with-motif-create.png') });
  } catch (problem) {
    problems.push(`flow failed: ${problem}`);
    try {
      const dump = await page.evaluate(() => {
        const dock = document.querySelector('.sheet-motif-dock');
        const button = document.querySelector('.motif-dock-generate');
        return {
          dock: dock ? (dock.innerText ?? '').slice(0, 1200) : 'no dock',
          error: document.querySelector('.motif-error p')?.textContent ?? null,
          status: document.querySelector('.motif-status span')?.textContent ?? null,
          generateDisabled: button ? button.disabled : null,
          model: document.querySelector('.motif-dock-model select')?.value ?? null,
        };
      });
      console.log('FAILURE DUMP', JSON.stringify(dump, null, 2));
      await page.screenshot({ path: path.join(outDir, 'failure.png') });
    } catch {
      // Browser may already be closed.
    }
  } finally {
    if (pageErrors.length) problems.push(...pageErrors.map((error) => `page error: ${error}`));
    await browser.close();
  }

  const report = {
    baseUrl,
    generatedAt: new Date().toISOString(),
    editPrompt,
    createPrompt,
    problems,
  };
  fs.writeFileSync(path.join(outDir, 'motif-dock-report.json'), JSON.stringify(report, null, 2));
  if (problems.length) {
    console.error(`Motif dock check FAILED (${problems.length})`);
    for (const problem of problems) console.error(`  - ${problem}`);
    process.exit(1);
  }
  console.log('Motif dock check passed. Screenshots in ' + outDir);
}

await run();
