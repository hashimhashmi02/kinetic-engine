// Frame-time check for the landing page. Scrolls the whole journey in headless Chrome and
// records every frame, once at laptop size and once at phone size with the CPU slowed 4x
// (Lighthouse's stand-in for a mid-range phone), then compares them with the budgets in
// docs/LANDING.md.
//
//   pnpm build && pnpm preview          # in one terminal
//   node scripts/frames.mjs [url]       # in another; Chrome must be installed
//
// Set CHROME to Chrome's path if it is not in the usual place.

import { existsSync } from "node:fs";
import puppeteer from "puppeteer-core";

const url = process.argv[2] ?? "http://localhost:4321/";
const chrome =
  process.env.CHROME ??
  [
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
  ].find(existsSync);
if (!chrome) {
  console.error("Chrome not found; set CHROME to its path.");
  process.exit(2);
}

// Budgets, in milliseconds per frame.
const BUDGETS = {
  laptop: { p95: 1000 / 60 },
  phone: { mean: 1000 / 60, p95: 1000 / 30 },
};

const browser = await puppeteer.launch({ executablePath: chrome, headless: true });

async function measure(viewport, cpu) {
  const page = await browser.newPage();
  await page.setViewport(viewport);
  const cdp = await page.createCDPSession();
  await cdp.send("Emulation.setCPUThrottlingRate", { rate: cpu });
  await page.goto(url, { waitUntil: "networkidle0" });
  // Let the Three.js layer start, as it does once the browser is idle.
  await new Promise((r) => setTimeout(r, 3000));
  const stats = await page.evaluate(async () => {
    const journey = document.querySelector("#journey");
    const total = journey.offsetHeight - innerHeight;
    const frames = [];
    let last = performance.now();
    const start = last;
    await new Promise((resolve) => {
      function step(now) {
        frames.push(now - last);
        last = now;
        const p = (now - start) / 10000;
        scrollTo(0, total * Math.min(p, 1));
        if (p < 1) requestAnimationFrame(step);
        else resolve();
      }
      requestAnimationFrame(step);
    });
    frames.shift();
    const sorted = [...frames].sort((a, b) => a - b);
    return {
      frames: frames.length,
      mean: frames.reduce((a, b) => a + b, 0) / frames.length,
      p95: sorted[Math.floor(0.95 * (sorted.length - 1))],
      worst: sorted[sorted.length - 1],
    };
  });
  await page.close();
  return stats;
}

const results = {
  laptop: await measure({ width: 1440, height: 900, deviceScaleFactor: 1 }, 1),
  phone: await measure({ width: 390, height: 844, deviceScaleFactor: 3, isMobile: true, hasTouch: true }, 4),
};
await browser.close();

let ok = true;
for (const [name, r] of Object.entries(results)) {
  const budget = BUDGETS[name];
  const misses = Object.entries(budget).filter(([k, limit]) => r[k] > limit);
  ok &&= misses.length === 0;
  console.log(
    `${name.padEnd(7)} ${r.frames} frames  mean ${r.mean.toFixed(1)} ms  p95 ${r.p95.toFixed(1)} ms  worst ${r.worst.toFixed(1)} ms  ` +
      (misses.length ? `over budget: ${misses.map(([k, l]) => `${k} > ${l.toFixed(1)}`).join(", ")}` : "within budget"),
  );
}
process.exit(ok ? 0 : 1);
