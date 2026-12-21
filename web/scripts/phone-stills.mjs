#!/usr/bin/env node
/**
 * Phone stills for the landing, from the phone app's DEV-ONLY demo transport (labelled demo data).
 *   npm run dev -- --port 5173 ; node scripts/phone-stills.mjs [--app http://127.0.0.1:5173]
 * Writes landing/src/assets/phone/{home,designs,editor,undo}-780.webp via a PNG in os.tmpdir().
 * `undo` opens the Designs screen's Undo confirmation sheet.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import puppeteer from 'puppeteer-core';

const index = process.argv.indexOf('--app');
const app = (index > 0 ? process.argv[index + 1] : 'http://127.0.0.1:5173').replace(/\/+$/, '');
const executablePath = process.env.CHROME_PATH ?? ['/usr/bin/google-chrome', '/usr/bin/chromium-browser'].find((p) => fs.existsSync(p));
const browser = await puppeteer.launch({ executablePath, headless: 'new', args: ['--no-sandbox', '--hide-scrollbars'] });
const out = path.resolve('landing/src/assets/phone');
for (const [name, hash, button] of [['home', '#home'], ['designs', '#designs'], ['editor', '#design-editor'], ['undo', '#designs', 'Undo last apply']]) {
  const page = await browser.newPage();
  await page.setViewport({ width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
  await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: 'dark' }, { name: 'prefers-reduced-motion', value: 'reduce' }]);
  await page.goto(`${app}/?demo=bridge${hash}`, { waitUntil: 'networkidle2' });
  await new Promise((resolve) => setTimeout(resolve, 1500));
  if (button) {
    await page.evaluate((label) => {
      [...document.querySelectorAll('button')].find((node) => node.textContent.trim().includes(label))?.click();
    }, button);
    await new Promise((resolve) => setTimeout(resolve, 1200));
  }
  const png = path.join(os.tmpdir(), `remotif-phone-${name}.png`);
  await page.screenshot({ path: png });
  execFileSync('python3', ['-c', `from PIL import Image; Image.open(${JSON.stringify(png)}).convert('RGB').save(${JSON.stringify(path.join(out, `${name}-780.webp`))}, 'WEBP', quality=80, method=6)`]);
  console.log(name);
  await page.close();
}
await browser.close();
