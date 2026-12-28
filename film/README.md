# Linsang v1.0 launch film

60.0 seconds at 60 fps, 3,600 frames per format. The 118 BPM score and edit share the event times in `cues.json`. Keep the matching scene boundaries in `scenes.js` in sync when retiming.

From the repository root, use Node 24, Chromium with WebGL2, FFmpeg, Python 3 and NumPy. Set `CHROME_PATH` if the renderer cannot find Chromium.

```sh
node film/render.mjs --sheet
python3 film/audio.py
node film/render.mjs --format 16x9 --fps 60 --jobs 4
node film/render.mjs --format 9x16 --fps 60 --jobs 4
```

The sheet command writes both contact sheets under `film/out/`. Generate the score before encoding so the renderer muxes the current master. Outputs are `linsang_1gb_1080p60.mp4` (1920×1080) and `linsang_1gb_vertical60.mp4` (1080×1920). Reduce jobs if software rendering exhausts memory.

For frame inspection, serve `film/` over local HTTP and open `cinema.html`. Wait for `window.__ready`, then run `setFrame(22.6, '9x16')` or `setFrame(54.4, '16x9')` in the console. Match the viewport to the requested aspect. Playback is externally clocked. Frame indices 0–3599 sample seconds at index / 60. Seeking to 60 shows black.

The race uses a shared benchmark clock. It reaches 1.22 seconds at film time 32.3, then speeds up to show the remaining finishes before the cut. The three bars divide that clock by each measured latency.
