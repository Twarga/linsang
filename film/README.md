# 1 Gigabyte.

Linsang v1.0 launch film · 62 seconds · 3,720 frames per format at 60 fps.

Run from the repository root with Python 3, NumPy, FFmpeg, Node.js 24 and Chrome or Chromium. Set `CHROME_PATH` if the browser is outside the renderer’s search paths. Use Adwaita Sans and JetBrainsMono Nerd Font Mono for consistent type across workers.

```sh
python3 film/audio.py
node film/render.mjs --sheet
node film/render.mjs --format 16x9 --fps 60 --jobs 8
node film/render.mjs --format 9x16 --fps 60 --jobs 8
```

Inspect both `film/out/contact_sheet_*.png` files before encoding. The renderer muxes `film/out/score_master.wav` when present and otherwise exports silent video. Regenerate the score after any change to `cues.json`, including the first render with this manifest.

The masters are `film/out/linsang_1gb_1080p60.mp4` and `film/out/linsang_1gb_vertical60.mp4`. For a single frame, serve `film/` over HTTP, open `cinema.html`, wait for `window.__ready`, then call `window.setFrame(42.5, '9x16')`.
