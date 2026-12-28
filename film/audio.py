#!/usr/bin/env python3
"""Driving 118 BPM cinema teaser score & cue-locked mechanical foley for Linsang v2.

Pure Python 3 + NumPy + stdlib wave (zero scipy). Reads film/cues.json dynamically,
synthesizes 48 kHz stereo PCM -> film/out/score_raw.wav, and masters via ffmpeg
loudnorm (I=-14 LUFS, TP=-1.5 dB, LRA=8) -> film/out/score_master.wav.
"""

from __future__ import annotations

import json
import subprocess
import wave
from pathlib import Path

import numpy as np

SR = 48_000
DEFAULT_CUES = {
    "duration": 60.0,
    "bpm": 118,
    "shutter_slam": 2.6,
    "bayonet_clicks": [7.5, 10.0, 12.5],
    "ui_dive": 14.5,
    "siteforge_type": [16.2, 18.0],
    "docvault_scan": [20.8, 23.6],
    "humanvoice_wipe": [26.8, 29.0],
    "race_start": 31.4,
    "linsang_finish": 32.3,
    "bench_cuts": [37.5, 41.0],
    "rapid_cuts": [44.0, 45.5, 47.0, 48.5, 50.0],
    "iris_close": 52.0,
    "monogram_lock": 54.4,
    "eye_ignite": 55.6,
}


def midi_hz(note: float) -> float:
    return 440.0 * (2.0 ** ((note - 69.0) / 12.0))


def lp_fft(x: np.ndarray, cutoff_hz: float) -> np.ndarray:
    n = x.shape[0]
    f = np.fft.rfftfreq(n, 1.0 / SR)
    h = 1.0 / np.sqrt(1.0 + (f / max(cutoff_hz, 20.0)) ** 4)
    return np.fft.irfft(np.fft.rfft(x) * h, n=n).astype(np.float32)


def bp_fft(x: np.ndarray, lo: float, hi: float) -> np.ndarray:
    n = x.shape[0]
    f = np.fft.rfftfreq(n, 1.0 / SR)
    hp = (f / max(lo, 20.0)) ** 2 / (1.0 + (f / max(lo, 20.0)) ** 2)
    lp = 1.0 / (1.0 + (f / max(hi, lo + 20.0)) ** 2)
    return np.fft.irfft(np.fft.rfft(x) * (hp * lp), n=n).astype(np.float32)


def add_st(bl: np.ndarray, br: np.ndarray, t_sec: float, sig: np.ndarray, pan: float = 0.0, gain: float = 1.0) -> None:
    i0 = int(round(t_sec * SR))
    if i0 >= bl.shape[0] or i0 + sig.shape[0] <= 0:
        return
    s0 = max(0, -i0)
    d0 = max(0, i0)
    c = min(sig.shape[0] - s0, bl.shape[0] - d0)
    if c <= 0:
        return
    ang = (pan + 1.0) * (np.pi / 4.0)
    seg = sig[s0 : s0 + c]
    bl[d0 : d0 + c] += seg * float(np.cos(ang) * gain)
    br[d0 : d0 + c] += seg * float(np.sin(ang) * gain)


def kick(gain: float = 0.38, f_hi: float = 148.0, f_lo: float = 42.0, dur: float = 0.28) -> np.ndarray:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    f = f_lo + (f_hi - f_lo) * np.exp(-t * 28.0)
    ph = 2.0 * np.pi * np.cumsum(f) / SR
    env = (1.0 - np.exp(-t / 0.002)) * np.exp(-t / 0.095)
    click = np.exp(-t / 0.003) * 0.14
    return ((np.sin(ph) + click) * env * gain).astype(np.float32)


def sub_boom(gain: float = 0.48, f_hi: float = 110.0, f_lo: float = 34.0, dur: float = 1.6) -> np.ndarray:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    f = f_lo + (f_hi - f_lo) * np.exp(-t * 7.5)
    ph = 2.0 * np.pi * np.cumsum(f) / SR
    env = (1.0 - np.exp(-t / 0.004)) * np.exp(-t / 0.55) * np.clip((dur - t) / 0.15, 0.0, 1.0)
    return (np.sin(ph) * env * gain).astype(np.float32)


def rim_tick(rng: np.random.Generator, freq: float = 1950.0, gain: float = 0.18) -> np.ndarray:
    n = int(SR * 0.045)
    t = np.arange(n, dtype=np.float32) / SR
    noise = bp_fft(rng.normal(0, 1, n).astype(np.float32), 1400.0, 6200.0)
    tone = np.sin(2.0 * np.pi * freq * t)
    env = np.exp(-t / 0.005)
    return ((0.62 * noise + 0.38 * tone) * env * gain).astype(np.float32)


def hat(rng: np.random.Generator, dur: float = 0.055, gain: float = 0.08) -> np.ndarray:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    noise = bp_fft(rng.normal(0, 1, n).astype(np.float32), 5500.0, 13000.0)
    env = np.exp(-t / 0.011)
    return (noise * env * gain).astype(np.float32)


def shutter_slam(rng: np.random.Generator) -> np.ndarray:
    n = int(SR * 0.45)
    t = np.arange(n, dtype=np.float32) / SR
    metal = bp_fft(rng.normal(0, 1, n).astype(np.float32), 600.0, 4800.0) * np.exp(-t / 0.018)
    clack = np.sin(2.0 * np.pi * 1680.0 * t) * np.exp(-t / 0.014) + 0.6 * np.sin(2.0 * np.pi * 3180.0 * t) * np.exp(-t / 0.009)
    body = sub_boom(0.55, 132.0, 36.7, 0.45)
    return (0.48 * metal + 0.34 * clack + 0.92 * body).astype(np.float32)


def bayonet_lock(rng: np.random.Generator, pitch: float = 1.0) -> np.ndarray:
    n = int(SR * 0.14)
    t = np.arange(n, dtype=np.float32) / SR
    s1 = bp_fft(rng.normal(0, 1, n).astype(np.float32), 1800.0 * pitch, 7200.0 * pitch) * np.exp(-t / 0.005)
    t2 = np.maximum(0.0, t - 0.032)
    m2 = (t >= 0.032).astype(np.float32)
    s2 = bp_fft(rng.normal(0, 1, n).astype(np.float32), 950.0 * pitch, 5400.0 * pitch) * np.exp(-t2 / 0.004)
    ring = (
        0.55 * np.sin(2.0 * np.pi * 1920.0 * pitch * t2) * np.exp(-t2 / 0.012)
        + 0.40 * np.sin(2.0 * np.pi * 3480.0 * pitch * t2) * np.exp(-t2 / 0.007)
        + 0.50 * np.sin(2.0 * np.pi * 220.0 * pitch * t2) * np.exp(-t2 / 0.02)
    )
    return (0.28 * s1 + m2 * (0.52 * s2 + 0.38 * ring)).astype(np.float32)


def pulse_bass(freq: float, dur: float, gain: float = 0.24) -> np.ndarray:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    # Warm sawtooth approximation filtered cleanly
    saw = np.zeros(n, dtype=np.float32)
    for k in range(1, 7):
        saw += ((-1) ** (k + 1)) * (1.0 / k) * np.sin(2.0 * np.pi * freq * k * t)
    env = (1.0 - np.exp(-t / 0.006)) * np.exp(-t / max(dur * 0.6, 0.08))
    return lp_fft(saw * env * gain, 520.0)


def synth_chord(freqs: list[float], dur: float, gain: float = 0.16, fi: float = 0.6, fo: float = 1.2) -> tuple[np.ndarray, np.ndarray]:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    env = np.clip(t / max(fi, 0.04), 0.0, 1.0)
    env = env * env * (3.0 - 2.0 * env)
    fo_e = np.clip((dur - t) / max(fo, 0.04), 0.0, 1.0)
    fo_e = fo_e * fo_e * (3.0 - 2.0 * fo_e)
    env *= fo_e
    l = np.zeros(n, dtype=np.float32)
    r = np.zeros(n, dtype=np.float32)
    for i, f in enumerate(freqs):
        d = 0.0022 * (1 if i % 2 == 0 else -1)
        for h, amp in ((1.0, 0.7), (2.0, 0.22), (3.0, 0.09)):
            l += amp * np.sin(2.0 * np.pi * f * (1.0 - d) * h * t + i * 0.4)
            r += amp * np.sin(2.0 * np.pi * f * (1.0 + d) * h * t + i * 0.9)
    sc = gain / max(len(freqs), 1)
    return lp_fft(l * env * sc, 1300.0), lp_fft(r * env * sc, 1300.0)


def key_clack(rng: np.random.Generator) -> np.ndarray:
    n = int(SR * 0.032)
    t = np.arange(n, dtype=np.float32) / SR
    b = bp_fft(rng.normal(0, 1, n).astype(np.float32), 1600.0, 5800.0)
    body = np.sin(2.0 * np.pi * rng.uniform(380.0, 540.0) * t) * np.exp(-t / 0.005)
    return ((0.55 * b * np.exp(-t / 0.003) + 0.35 * body) * 0.16).astype(np.float32)


def whoosh(rng: np.random.Generator, dur: float = 1.6, lo: float = 300.0, hi: float = 3800.0, gain: float = 0.22) -> tuple[np.ndarray, np.ndarray]:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    env = np.sin(np.pi * np.clip(t / dur, 0.0, 1.0)) ** 1.4
    raw = rng.normal(0, 1, n).astype(np.float32)
    mid = bp_fft(raw, lo, hi) * env * gain
    shimmer = np.sin(2.0 * np.pi * (440.0 + 380.0 * (t / dur)) * t) * env * (gain * 0.14)
    pan = np.linspace(0.0, 1.0, n, dtype=np.float32)
    l = (mid + shimmer) * np.sqrt(1.0 - 0.6 * pan)
    r = (mid + np.roll(shimmer, 180)) * np.sqrt(0.4 + 0.6 * pan)
    return l.astype(np.float32), r.astype(np.float32)


def laser_hum(dur: float = 2.6, gain: float = 0.12) -> tuple[np.ndarray, np.ndarray]:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    env = np.sin(np.pi * np.clip(t / dur, 0.0, 1.0)) ** 0.7
    f = 220.0 + 310.0 * (t / dur)
    ph = 2.0 * np.pi * np.cumsum(f) / SR
    s = (0.7 * np.sin(ph) + 0.3 * np.sin(ph * 1.5)) * env * gain
    return s.astype(np.float32), np.roll(s, 90).astype(np.float32)


def final_resolve() -> tuple[np.ndarray, np.ndarray]:
    dur = 4.6
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    sub = sub_boom(0.48, 92.0, 36.7, dur)
    pl, pr = synth_chord([midi_hz(m) for m in (38, 50, 57, 61, 66, 69, 76)], dur, gain=0.28, fi=0.06, fo=2.8)
    bell = (
        0.38 * np.sin(2.0 * np.pi * midi_hz(74) * t) * np.exp(-t / 1.8)
        + 0.25 * np.sin(2.0 * np.pi * midi_hz(81) * t) * np.exp(-t / 1.5)
        + 0.18 * np.sin(2.0 * np.pi * midi_hz(85) * t) * np.exp(-t / 1.3)
    ) * (1.0 - np.exp(-t / 0.01)) * 0.20
    return (sub * 0.85 + pl + bell).astype(np.float32), (sub * 0.85 + pr + np.roll(bell, 240)).astype(np.float32)


def make_ir(dur: float = 1.9, seed: int = 19) -> tuple[np.ndarray, np.ndarray]:
    rng = np.random.default_rng(seed)
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    d = np.exp(-t / 0.46)
    l = lp_fft(rng.normal(0, 1, n).astype(np.float32) * d, 2900.0) * np.clip(t / 0.018, 0.0, 1.0)
    r = lp_fft(rng.normal(0, 1, n).astype(np.float32) * d, 2800.0) * np.clip(t / 0.018, 0.0, 1.0)
    l /= max(np.sqrt(np.sum(l * l)), 1e-6)
    r /= max(np.sqrt(np.sum(r * r)), 1e-6)
    return l, r


def conv(x: np.ndarray, ir: np.ndarray) -> np.ndarray:
    sz = 1 << int(np.ceil(np.log2(x.shape[0] + ir.shape[0])))
    return np.fft.irfft(np.fft.rfft(x, sz) * np.fft.rfft(ir, sz), sz)[: x.shape[0]].astype(np.float32)


def load_cues(p: Path) -> dict:
    c = dict(DEFAULT_CUES)
    if p.is_file():
        data = json.loads(p.read_text(encoding="utf-8"))
        for k, v in data.items():
            if v is not None:
                c[k] = v
    return c


def main() -> None:
    film_dir = Path(__file__).resolve().parent
    out_dir = film_dir / "out"
    out_dir.mkdir(parents=True, exist_ok=True)
    cues = load_cues(film_dir / "cues.json")
    dur = float(cues.get("duration", 60.0))
    bpm = float(cues.get("bpm", 118.0))
    beat = 60.0 / bpm
    n = int(round(dur * SR))
    rng = np.random.default_rng(20261228)

    ml = np.zeros(n, dtype=np.float32)
    mr = np.zeros(n, dtype=np.float32)
    sl = np.zeros(n, dtype=np.float32)
    sr = np.zeros(n, dtype=np.float32)

    # Opening riser -> shutter slam
    slam_t = float(cues.get("shutter_slam", 2.6))
    wl, wr = whoosh(rng, max(0.8, slam_t - 0.15), 220.0, 2600.0, gain=0.18)
    ml[: min(n, wl.shape[0])] += wl[: min(n, wl.shape[0])]
    mr[: min(n, wr.shape[0])] += wr[: min(n, wr.shape[0])]
    add_st(sl, sr, slam_t, shutter_slam(rng), 0.0, 1.0)

    # Driving 118 BPM groove from 5.5s to 51.6s (drops cleanly for iris finale!)
    t_b = 5.5
    b_idx = 0
    while t_b < 51.5:
        if 31.0 <= t_b < 44.0 or 44.0 <= t_b < 51.5:
            # Punchy 4-on-floor race & rapid cuts
            add_st(ml, mr, t_b, kick(0.34 if b_idx % 4 == 0 else 0.28), 0.0, 1.0)
            add_st(ml, mr, t_b + beat * 0.5, hat(rng, gain=0.075), 0.25 if b_idx % 2 else -0.25, 1.0)
            if b_idx % 2 == 1:
                add_st(ml, mr, t_b, rim_tick(rng, 1850.0, 0.11), 0.15, 1.0)
            bass_m = 38 if (b_idx // 4) % 4 in (0, 2) else (34 if (b_idx // 4) % 4 == 1 else 41)
            add_st(ml, mr, t_b + beat * 0.5, pulse_bass(midi_hz(bass_m), beat * 0.45, 0.22), 0.0, 1.0)
        elif 5.5 <= t_b < 31.0:
            # Tight mechanical precision pulse
            if b_idx % 2 == 0:
                add_st(ml, mr, t_b, kick(0.24), 0.0, 1.0)
            add_st(ml, mr, t_b + beat * 0.5, hat(rng, gain=0.045), -0.2 if b_idx % 2 else 0.2, 1.0)
            bass_m = 38 if (b_idx // 8) % 2 == 0 else 34
            if b_idx % 1 == 0:
                add_st(ml, mr, t_b, pulse_bass(midi_hz(bass_m), beat * 0.48, 0.17), 0.0, 1.0)
        t_b += beat
        b_idx += 1

    # Harmonic beds (taut dark minor rising into bright Dmaj9 resolve)
    for t0, cdur, notes, g in [
        (slam_t, 12.6, [38, 45, 50, 57], 0.17),
        (15.0, 8.2, [34, 46, 53, 57, 62], 0.16),
        (23.2, 8.0, [41, 48, 52, 57, 60], 0.17),
        (31.0, 13.0, [38, 45, 50, 57, 60, 64], 0.20),
        (44.0, 8.0, [36, 48, 55, 57, 62], 0.19),
    ]:
        pl, pr = synth_chord([midi_hz(m) for m in notes], cdur, gain=g, fi=0.45, fo=0.9)
        i0 = int(round(t0 * SR))
        c = min(pl.shape[0], max(0, n - i0))
        if c > 0:
            ml[i0 : i0 + c] += pl[:c]
            mr[i0 : i0 + c] += pr[:c]

    # Exact foley cues
    for idx, tc in enumerate(cues.get("bayonet_clicks", [])):
        add_st(sl, sr, float(tc), bayonet_lock(rng, 0.92 + 0.09 * idx), -0.3 + 0.3 * idx, 1.0)

    dive_t = float(cues.get("ui_dive", 14.5))
    dl, dr = whoosh(rng, 0.9, 280.0, 4200.0, 0.24)
    i0 = int(round(dive_t * SR))
    c = min(dl.shape[0], max(0, n - i0))
    if c > 0:
        sl[i0 : i0 + c] += dl[:c]
        sr[i0 : i0 + c] += dr[:c]

    # Mechanical typing burst during SiteForge
    st_pair = cues.get("siteforge_type", [16.2, 18.0])
    if len(st_pair) == 2:
        t_k = float(st_pair[0])
        while t_k < float(st_pair[1]):
            add_st(sl, sr, t_k, key_clack(rng), rng.uniform(-0.25, 0.25), 0.9)
            t_k += float(rng.uniform(0.055, 0.095))

    # Optical scan hum during DocVault
    dv_pair = cues.get("docvault_scan", [20.8, 23.6])
    if len(dv_pair) == 2:
        ll, lr = laser_hum(max(0.6, float(dv_pair[1]) - float(dv_pair[0])), gain=0.11)
        i0 = int(round(float(dv_pair[0]) * SR))
        c = min(ll.shape[0], max(0, n - i0))
        if c > 0:
            sl[i0 : i0 + c] += ll[:c]
            sr[i0 : i0 + c] += lr[:c]
        add_st(sl, sr, float(dv_pair[1]), rim_tick(rng, 2240.0, 0.22), 0.0, 1.0)

    # Slop eraser blade sweep during HumanVoice
    hv_pair = cues.get("humanvoice_wipe", [26.8, 29.0])
    if len(hv_pair) == 2:
        hl, hr = whoosh(rng, max(0.5, float(hv_pair[1]) - float(hv_pair[0])), 650.0, 5600.0, gain=0.22)
        i0 = int(round(float(hv_pair[0]) * SR))
        c = min(hl.shape[0], max(0, n - i0))
        if c > 0:
            sl[i0 : i0 + c] += hl[:c]
            sr[i0 : i0 + c] += hr[:c]

    # Race start & Linsang finish snap
    add_st(sl, sr, float(cues.get("race_start", 31.4)), rim_tick(rng, 1600.0, 0.24), 0.0, 1.0)
    add_st(sl, sr, float(cues.get("linsang_finish", 32.3)), bayonet_lock(rng, 1.25), 0.0, 0.95)
    add_st(sl, sr, float(cues.get("linsang_finish", 32.3)), sub_boom(0.32, 100.0, 46.0, 0.7), 0.0, 1.0)

    for idx, tc in enumerate(cues.get("bench_cuts", []) + cues.get("rapid_cuts", [])):
        add_st(sl, sr, float(tc), shutter_slam(rng) if idx >= 2 else bayonet_lock(rng, 1.15), 0.0, 0.58)

    # Dramatic silence breath at 51.9s -> Final Monogram Dmaj9 + Vermilion Eye Chime
    breath = np.ones(n, dtype=np.float32)
    b0, b1 = int(SR * 51.85), int(SR * 52.35)
    if b1 < n:
        breath[b0:b1] = np.linspace(1.0, 0.08, b1 - b0, dtype=np.float32)
    ml *= breath
    mr *= breath

    eye_t = float(cues.get("eye_ignite", 55.6))
    fl, fr = final_resolve()
    i0 = int(round(eye_t * SR))
    c = min(fl.shape[0], max(0, n - i0))
    if c > 0:
        sl[i0 : i0 + c] += fl[:c]
        sr[i0 : i0 + c] += fr[:c]

    ir_l, ir_r = make_ir()
    wml, wmr = conv(ml, ir_l), conv(mr, ir_r)
    wsl, wsr = conv(sl, ir_l), conv(sr, ir_r)
    mix_l = 0.76 * ml + 0.24 * wml + 0.88 * sl + 0.14 * wsl
    mix_r = 0.76 * mr + 0.24 * wmr + 0.88 * sr + 0.14 * wsr

    t_all = np.arange(n, dtype=np.float32) / SR
    env = np.clip(t_all / 0.12, 0.0, 1.0) * np.clip((dur - t_all) / 1.4, 0.0, 1.0)
    mix_l = np.tanh(mix_l * env * 1.12) * 0.92
    mix_r = np.tanh(mix_r * env * 1.12) * 0.92
    pcm = np.clip(np.stack([mix_l, mix_r], axis=1) * 32767.0, -32767.0, 32767.0).astype("<i2")

    raw = out_dir / "score_raw.wav"
    with wave.open(str(raw), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())

    master = out_dir / "score_master.wav"
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-i", str(raw), "-af", "loudnorm=I=-14:TP=-1.5:LRA=8", "-ar", str(SR), "-ac", "2", str(master)],
        check=True,
    )
    print(f"wrote {raw} ({raw.stat().st_size // 1024} KB)")
    print(f"wrote {master} ({master.stat().st_size // 1024} KB)")


if __name__ == "__main__":
    main()
