#!/usr/bin/env node
// Deterministic 60 FPS parallel Chromium CDP renderer for Linsang "1 Gigabyte." launch film.
// Pure Node 24 stdlib (http, child_process, fs, native WebSocket) — zero npm installs.
//
// Usage:
//   node film/render.mjs --sheet
//   node film/render.mjs --format 16x9 --fps 60 --jobs 8
//   node film/render.mjs --format 9x16 --fps 60 --jobs 8

import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const FILM_DIR = path.dirname(fileURLToPath(import.meta.url));
const OUT_DIR = path.join(FILM_DIR, 'out');
fs.mkdirSync(OUT_DIR, { recursive: true });

function findChrome() {
  if (process.env.CHROME_PATH && fs.existsSync(process.env.CHROME_PATH)) {
    return process.env.CHROME_PATH;
  }
  const home = os.homedir();
  const candidates = [
    path.join(home, '.cache/ms-playwright/chromium-1260/chrome-linux64/chrome'),
    path.join(home, '.cache/ms-playwright/chromium-1259/chrome-linux64/chrome'),
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
  ];
  const hit = candidates.find((p) => fs.existsSync(p));
  if (!hit) throw new Error('Chrome/Chromium binary not found; set CHROME_PATH');
  return hit;
}

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.webp': 'image/webp',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.svg': 'image/svg+xml',
};

function startServer() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const urlPath = (req.url || '/').split('?')[0];
      const rel = urlPath === '/' ? 'cinema.html' : urlPath.replace(/^\/+/, '');
      const full = path.resolve(FILM_DIR, rel);
      if (!full.startsWith(FILM_DIR + path.sep) || !fs.existsSync(full) || fs.statSync(full).isDirectory()) {
        res.writeHead(404);
        res.end('not found');
        return;
      }
      const ext = path.extname(full).toLowerCase();
      res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
      fs.createReadStream(full).pipe(res);
    });
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      resolve({ server, port: addr.port });
    });
  });
}

function parseArgs(argv) {
  const out = { sheet: false, format: '16x9', fps: 60, jobs: 8, duration: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--sheet') out.sheet = true;
    else if (a === '--format') out.format = argv[++i];
    else if (a === '--fps') out.fps = Number(argv[++i]);
    else if (a === '--jobs') out.jobs = Number(argv[++i]);
    else if (a === '--duration') out.duration = Number(argv[++i]);
  }
  return out;
}

async function openTab(chromeBin, baseUrl, width, height, debugPort) {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'linsang-film-'));
  const proc = spawn(
    chromeBin,
    [
      '--headless=new',
      '--no-sandbox',
      '--disable-dev-shm-usage',
      '--hide-scrollbars',
      '--enable-webgl',
      '--use-gl=angle',
      '--use-angle=swiftshader',
      '--enable-unsafe-swiftshader',
      '--disable-background-timer-throttling',
      '--disable-renderer-backgrounding',
      `--user-data-dir=${profile}`,
      `--remote-debugging-port=${debugPort}`,
      `--window-size=${width},${height}`,
      'about:blank',
    ],
    { stdio: ['ignore', 'ignore', 'ignore'] },
  );

  let targets = null;
  for (let i = 0; i < 80; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${debugPort}/json/list`);
      if (r.ok) {
        targets = await r.json();
        break;
      }
    } catch {}
    await new Promise((r) => setTimeout(r, 120));
  }
  if (!targets) {
    proc.kill('SIGKILL');
    fs.rmSync(profile, { recursive: true, force: true });
    throw new Error(`Chromium CDP timed out on port ${debugPort}`);
  }
  const page = targets.find((t) => t.type === 'page') || targets[0];
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => {
    ws.addEventListener('open', res, { once: true });
    ws.addEventListener('error', rej, { once: true });
  });
  let seq = 0;
  const pending = new Map();
  ws.addEventListener('message', (ev) => {
    const msg = JSON.parse(String(ev.data));
    if (msg.id && pending.has(msg.id)) {
      const { res, rej } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? rej(new Error(msg.error.message)) : res(msg.result);
    }
  });
  const call = (method, params = {}) =>
    new Promise((res, rej) => {
      const id = ++seq;
      pending.set(id, { res, rej });
      ws.send(JSON.stringify({ id, method, params }));
    });
  const evalJs = async (expression) => {
    const r = await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.text || 'JS error in cinema page');
    return r.result?.value;
  };

  await call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  await call('Page.enable');
  await call('Page.navigate', { url: `${baseUrl}/cinema.html` });
  for (let i = 0; i < 120; i++) {
    const ready = await evalJs('Boolean(window.__ready)').catch(() => false);
    if (ready) break;
    await new Promise((r) => setTimeout(r, 100));
  }
  const ok = await evalJs('Boolean(window.__ready && typeof window.setFrame === "function")');
  if (!ok) {
    ws.close();
    proc.kill('SIGKILL');
    fs.rmSync(profile, { recursive: true, force: true });
    throw new Error('cinema.html never signaled window.__ready');
  }

  return {
    call,
    evalJs,
    close() {
      try {
        ws.close();
      } catch {}
      proc.kill('SIGKILL');
      fs.rmSync(profile, { recursive: true, force: true });
    },
  };
}

async function renderContactSheets(chromeBin, baseUrl, duration) {
  const times = Array.from({ length: 16 }, (_, i) => Number(((i + 0.5) * (duration / 16)).toFixed(2)));
  for (const [aspect, w, h, tw, th] of [
    ['16x9', 1920, 1080, 480, 270],
    ['9x16', 1080, 1920, 270, 480],
  ]) {
    const dir = path.join(OUT_DIR, `sheet_${aspect}`);
    fs.rmSync(dir, { recursive: true, force: true });
    fs.mkdirSync(dir, { recursive: true });
    const tab = await openTab(chromeBin, baseUrl, w, h, aspect === '16x9' ? 9410 : 9420);
    let totalMs = 0;
    try {
      for (let i = 0; i < times.length; i++) {
        const t = times[i];
        const t0 = performance.now();
        await tab.evalJs(`window.setFrame(${t}, "${aspect}"); new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))`);
        const { data } = await tab.call('Page.captureScreenshot', { format: 'png' });
        totalMs += performance.now() - t0;
        const f = path.join(dir, `f_${String(i).padStart(2, '0')}.png`);
        fs.writeFileSync(f, Buffer.from(data, 'base64'));
      }
      console.log(`  [${aspect}] avg frame+capture: ${(totalMs / times.length).toFixed(1)} ms`);
      // Save 4 key full-resolution stills on 16x9
      if (aspect === '16x9') {
        for (const [label, t] of [
          ['still_act1.png', 5.2],
          ['still_act2.png', 14.8],
          ['still_act4.png', 36.5],
          ['still_act6.png', 58.0],
        ]) {
          await tab.evalJs(`window.setFrame(${t}, "16x9"); new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))`);
          const { data } = await tab.call('Page.captureScreenshot', { format: 'png' });
          fs.writeFileSync(path.join(OUT_DIR, label), Buffer.from(data, 'base64'));
        }
      }
    } finally {
      tab.close();
    }
    const sheetOut = path.join(OUT_DIR, `contact_sheet_${aspect}.png`);
    execFileSync(
      'ffmpeg',
      [
        '-v', 'error', '-y',
        '-pattern_type', 'glob', '-i', path.join(dir, 'f_*.png'),
        '-vf', `scale=${tw}:${th},tile=4x4:padding=8:margin=8:color=0x0b0b0a`,
        '-frames:v', '1',
        sheetOut,
      ],
      { stdio: 'inherit' },
    );
    console.log(`wrote ${sheetOut} (times: ${times.join(', ')})`);
  }
}

async function renderSegment(chromeBin, baseUrl, aspect, w, h, fps, startFrame, endFrame, segPath, debugPort) {
  const tab = await openTab(chromeBin, baseUrl, w, h, debugPort);
  const ff = spawn(
    'ffmpeg',
    [
      '-v', 'error', '-y',
      '-f', 'image2pipe',
      '-vcodec', 'mjpeg',
      '-framerate', String(fps),
      '-i', '-',
      '-c:v', 'libx264',
      '-preset', 'medium',
      '-crf', '17',
      '-pix_fmt', 'yuv420p',
      '-an',
      segPath,
    ],
    { stdio: ['pipe', 'ignore', 'pipe'] },
  );
  let ffErr = '';
  ff.stderr.on('data', (d) => (ffErr += String(d)));

  try {
    for (let f = startFrame; f < endFrame; f++) {
      const t = f / fps;
      await tab.evalJs(`window.setFrame(${t.toFixed(5)}, "${aspect}"); true`);
      const { data } = await tab.call('Page.captureScreenshot', { format: 'jpeg', quality: 95 });
      const buf = Buffer.from(data, 'base64');
      if (!ff.stdin.write(buf)) {
        await new Promise((r) => ff.stdin.once('drain', r));
      }
      if ((f - startFrame) % 120 === 0 && f > startFrame) {
        console.log(`  [${aspect} seg ${path.basename(segPath)}] ${f - startFrame}/${endFrame - startFrame}`);
      }
    }
    ff.stdin.end();
    await new Promise((res, rej) => {
      ff.on('close', (code) => (code === 0 ? res() : rej(new Error(`ffmpeg seg failed (${code}): ${ffErr}`))));
    });
  } finally {
    tab.close();
  }
}

async function main() {
  const opt = parseArgs(process.argv.slice(2));
  const cuesPath = path.join(FILM_DIR, 'cues.json');
  const cues = fs.existsSync(cuesPath) ? JSON.parse(fs.readFileSync(cuesPath, 'utf8')) : { duration: 62.0 };
  const duration = opt.duration ?? Number(cues.duration || 62.0);
  const chromeBin = findChrome();
  const { server, port } = await startServer();
  const baseUrl = `http://127.0.0.1:${port}`;
  try {
    if (opt.sheet) {
      await renderContactSheets(chromeBin, baseUrl, duration);
      return;
    }
    const aspect = opt.format === '9x16' ? '9x16' : '16x9';
    const [w, h] = aspect === '9x16' ? [1080, 1920] : [1920, 1080];
    const fps = opt.fps;
    const jobs = Math.max(1, opt.jobs);
    const totalFrames = Math.round(duration * fps);
    const per = Math.ceil(totalFrames / jobs);
    const t0 = Date.now();
    console.log(`rendering ${aspect} (${w}x${h}) @ ${fps} fps — ${totalFrames} frames across ${jobs} workers...`);

    const segs = [];
    const tasks = [];
    for (let j = 0; j < jobs; j++) {
      const a = j * per;
      const b = Math.min(totalFrames, (j + 1) * per);
      if (a >= b) break;
      const segPath = path.join(OUT_DIR, `seg_${aspect}_${String(j).padStart(2, '0')}.mp4`);
      segs.push(segPath);
      tasks.push(renderSegment(chromeBin, baseUrl, aspect, w, h, fps, a, b, segPath, 9500 + j * 3 + (aspect === '9x16' ? 100 : 0)));
    }
    await Promise.all(tasks);

    const listPath = path.join(OUT_DIR, `segs_${aspect}.txt`);
    fs.writeFileSync(listPath, segs.map((s) => `file '${path.basename(s)}'`).join('\n') + '\n');
    const silentMp4 = path.join(OUT_DIR, `silent_${aspect}.mp4`);
    execFileSync('ffmpeg', ['-v', 'error', '-y', '-f', 'concat', '-safe', '0', '-i', listPath, '-c', 'copy', silentMp4], {
      cwd: OUT_DIR,
      stdio: 'inherit',
    });

    const masterWav = path.join(OUT_DIR, 'score_master.wav');
    const outName = aspect === '9x16' ? 'linsang_1gb_vertical60.mp4' : 'linsang_1gb_1080p60.mp4';
    const finalMp4 = path.join(OUT_DIR, outName);
    if (fs.existsSync(masterWav)) {
      execFileSync(
        'ffmpeg',
        [
          '-v', 'error', '-y',
          '-i', silentMp4,
          '-i', masterWav,
          '-c:v', 'copy',
          '-c:a', 'aac', '-b:a', '256k',
          '-movflags', '+faststart',
          '-shortest',
          finalMp4,
        ],
        { stdio: 'inherit' },
      );
      fs.rmSync(silentMp4, { force: true });
    } else {
      fs.renameSync(silentMp4, finalMp4);
    }
    for (const s of segs) fs.rmSync(s, { force: true });
    fs.rmSync(listPath, { force: true });
    console.log(`done in ${((Date.now() - t0) / 1000).toFixed(1)} s -> ${finalMp4} (${(fs.statSync(finalMp4).size / 1048576).toFixed(2)} MB)`);
  } finally {
    server.close();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
