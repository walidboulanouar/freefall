// Offscreen browser driver: JSON lines on stdin, JSON lines on stdout. Renders only the
// synthetic page over file://, with the network off. It never sees the Mac's own screen.
import { createRequire } from 'node:module';
import { createInterface } from 'node:readline';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright');
const here = path.dirname(fileURLToPath(import.meta.url));
const browser = await chromium.launch({ headless: true });
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2, offline: true });
const page = await ctx.newPage();
await page.goto(pathToFileURL(path.join(here, 'desk.html')).href);
const ops = {
  build: ({ spec }) => page.evaluate((s) => build(s), spec),
  truth: () => page.evaluate(() => truth()),
  log: () => page.evaluate(() => window.log),
  state: () => page.evaluate(() => ({ ...V })),
  shot: async () => (await page.screenshot({ type: 'jpeg', quality: 95, scale: 'device', animations: 'allow', caret: 'initial' })).toString('base64'),
  mouse: async ({ kind, x, y }) => { await page.mouse.move(x, y); if (kind === 'down') await page.mouse.down(); if (kind === 'up') await page.mouse.up(); },
};
console.log(JSON.stringify({ ready: true }));
for await (const line of createInterface({ input: process.stdin })) {
  const m = JSON.parse(line);
  if (m.op === 'quit') break;
  try { console.log(JSON.stringify({ ok: (await ops[m.op](m)) ?? null })); } catch (e) { console.log(JSON.stringify({ error: String(e) })); }
}
await browser.close().catch(() => {});
process.exit(0);
