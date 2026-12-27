#!/usr/bin/env python3
"""Procedural cinema score & cue-locked mechanical foley for Linsang '1 Gigabyte.'

Pure Python 3 + NumPy + stdlib wave (zero external audio deps / zero scipy).
Reads film/cues.json and renders 48 kHz stereo PCM -> film/out/score_raw.wav,
then masters via ffmpeg loudnorm (-14 LUFS) -> film/out/score_master.wav.
"""

from __future__ import annotations

import json
import subprocess
import wave
from pathlib import Path

import numpy as np

SR = 48_000
DEFAULT_DURATION = 62.0

DEFAULT_CUES = {
    "duration": DEFAULT_DURATION,
    "title_drop": 4.2,
    "camera_in": 8.5,
    "bayonet_clicks": [12.0, 14.2, 16.4],
    "paper_flash_1": 18.2,
    "prism_in": 20.5,
    "studio_cuts": [24.0, 27.0, 30.0],
    "bench_in": 33.0,
    "bench_ticks": [34.2, 37.8, 41.4, 44.0],
    "paper_flash_2": 46.5,
    "lockup_in": 54.5,
    "eye_ignite": 56.6,
}


def midi_hz(note: float) -> float:
    return 440.0 * (2.0 ** ((note - 69.0) / 12.0))


def onepole_lp(x: np.ndarray, cutoff_hz: float) -> np.ndarray:
    """Fast vectorized FFT-based gentle low-pass filter (smooth, zero ringing)."""
    n = x.shape[0]
    freqs = np.fft.rfftfreq(n, d=1.0 / SR)
    h = 1.0 / np.sqrt(1.0 + (freqs / max(cutoff_hz, 20.0)) ** 4)
    return np.fft.irfft(np.fft.rfft(x) * h, n=n).astype(np.float32)


def bandpass_fft(x: np.ndarray, lo_hz: float, hi_hz: float) -> np.ndarray:
    n = x.shape[0]
    freqs = np.fft.rfftfreq(n, d=1.0 / SR)
    hp = (freqs / max(lo_hz, 20.0)) ** 2 / (1.0 + (freqs / max(lo_hz, 20.0)) ** 2)
    lp = 1.0 / (1.0 + (freqs / max(hi_hz, lo_hz + 20.0)) ** 2)
    return np.fft.irfft(np.fft.rfft(x) * (hp * lp), n=n).astype(np.float32)


def add_stereo(buf_l: np.ndarray, buf_r: np.ndarray, t_sec: float, sig: np.ndarray, pan: float = 0.0, gain: float = 1.0) -> None:
    i0 = int(round(t_sec * SR))
    if i0 >= buf_l.shape[0] or i0 + sig.shape[0] <= 0:
        return
    s0 = max(0, -i0)
    d0 = max(0, i0)
    count = min(sig.shape[0] - s0, buf_l.shape[0] - d0)
    if count <= 0:
        return
    angle = (pan + 1.0) * (np.pi / 4.0)
    gl = float(np.cos(angle) * gain)
    gr = float(np.sin(angle) * gain)
    seg = sig[s0 : s0 + count]
    buf_l[d0 : d0 + count] += seg * gl
    buf_r[d0 : d0 + count] += seg * gr


def synth_felt_piano(freq: float, dur: float, vel: float = 0.5, rng: np.random.Generator | None = None) -> np.ndarray:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    # Warm fundamental + soft detuned chorus harmonics (felt-damped high partials).
    sig = (
        1.00 * np.sin(2 * np.pi * freq * t)
        + 0.42 * np.sin(2 * np.pi * freq * 2.0012 * t) * np.exp(-t * 2.1)
        + 0.16 * np.sin(2 * np.pi * freq * 3.003 * t) * np.exp(-t * 4.0)
        + 0.05 * np.sin(2 * np.pi * freq * 4.006 * t) * np.exp(-t * 6.5)
    )
    attack = 1.0 - np.exp(-t / 0.008)
    decay = np.exp(-t / max(dur * 0.42, 0.35))
    fade_out = np.clip((dur - t) / 0.08, 0.0, 1.0)
    env = attack * decay * fade_out
    out = sig * env * vel
    if rng is not None:
        # Subtle felt hammer thump
        h_len = min(n, int(SR * 0.03))
        thump = bandpass_fft(rng.normal(0, 1, h_len).astype(np.float32), 120.0, 520.0)
        thump *= np.exp(-np.arange(h_len, dtype=np.float32) / (SR * 0.006)) * (vel * 0.12)
        out[:h_len] += thump
    return out.astype(np.float32)


def synth_pad_chord(freqs: list[float], dur: float, gain: float = 0.16, fade_in: float = 1.1, fade_out: float = 1.6) -> tuple[np.ndarray, np.ndarray]:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    env = np.clip(t / max(fade_in, 0.05), 0.0, 1.0)
    env = env * env * (3.0 - 2.0 * env)  # smoothstep in
    fo = np.clip((dur - t) / max(fade_out, 0.05), 0.0, 1.0)
    fo = fo * fo * (3.0 - 2.0 * fo)
    env *= fo
    left = np.zeros(n, dtype=np.float32)
    right = np.zeros(n, dtype=np.float32)
    for idx, f in enumerate(freqs):
        # Gentle stereo detune for analog cello warmth
        dl = 1.0 - 0.0018 * (1 if idx % 2 == 0 else -1)
        dr = 1.0 + 0.0018 * (1 if idx % 2 == 0 else -1)
        ph_l = 0.37 * idx
        ph_r = 1.13 * idx
        for h, amp in ((1.0, 0.72), (2.0, 0.22), (3.0, 0.07)):
            left += amp * np.sin(2 * np.pi * f * dl * h * t + ph_l)
            right += amp * np.sin(2 * np.pi * f * dr * h * t + ph_r)
    scale = gain / max(len(freqs), 1)
    left = onepole_lp(left * env * scale, 1150.0)
    right = onepole_lp(right * env * scale, 1150.0)
    return left, right


def synth_sub_hit(freq_start: float = 82.0, freq_end: float = 36.7, dur: float = 1.4, gain: float = 0.42) -> np.ndarray:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    inst_f = freq_end + (freq_start - freq_end) * np.exp(-t * 9.0)
    phase = 2.0 * np.pi * np.cumsum(inst_f) / SR
    env = (1.0 - np.exp(-t / 0.006)) * np.exp(-t / 0.48) * np.clip((dur - t) / 0.12, 0.0, 1.0)
    return (np.sin(phase) * env * gain).astype(np.float32)


def synth_bayonet_click(rng: np.random.Generator, pitch_mul: float = 1.0) -> np.ndarray:
    """Two-stage machined aluminum camera-lens bayonet lock click."""
    n = int(SR * 0.12)
    t = np.arange(n, dtype=np.float32) / SR
    # Stage 1: sliding ring friction + detent tick at 0ms
    burst1 = bandpass_fft(rng.normal(0, 1, n).astype(np.float32), 1800.0 * pitch_mul, 6800.0 * pitch_mul)
    env1 = np.exp(-t / 0.0045)
    # Stage 2: firm spring-loaded lock snap at 26ms
    t2 = np.maximum(0.0, t - 0.026)
    mask2 = (t >= 0.026).astype(np.float32)
    burst2 = bandpass_fft(rng.normal(0, 1, n).astype(np.float32), 900.0 * pitch_mul, 5200.0 * pitch_mul)
    ring = (
        0.55 * np.sin(2 * np.pi * 1840.0 * pitch_mul * t2) * np.exp(-t2 / 0.011)
        + 0.35 * np.sin(2 * np.pi * 3420.0 * pitch_mul * t2) * np.exp(-t2 / 0.006)
        + 0.45 * np.sin(2 * np.pi * 240.0 * pitch_mul * t2) * np.exp(-t2 / 0.018)
    )
    sig = 0.22 * burst1 * env1 + mask2 * (0.48 * burst2 * np.exp(-t2 / 0.004) + 0.36 * ring)
    return sig.astype(np.float32)


def synth_paper_snap(rng: np.random.Generator) -> np.ndarray:
    n = int(SR * 0.22)
    t = np.arange(n, dtype=np.float32) / SR
    noise = bandpass_fft(rng.normal(0, 1, n).astype(np.float32), 450.0, 2900.0)
    env = (1.0 - np.exp(-t / 0.008)) * np.exp(-t / 0.055)
    return (noise * env * 0.24).astype(np.float32)


def synth_bar_tick(freq: float = 680.0, dur: float = 0.075) -> np.ndarray:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    sig = np.sin(2 * np.pi * freq * t) + 0.25 * np.sin(2 * np.pi * freq * 2.76 * t)
    env = (1.0 - np.exp(-t / 0.002)) * np.exp(-t / 0.018)
    return (sig * env * 0.16).astype(np.float32)


def synth_prism_sweep(dur: float = 2.6) -> tuple[np.ndarray, np.ndarray]:
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    env = np.sin(np.pi * np.clip(t / dur, 0.0, 1.0)) ** 1.6
    # Shimmering warm harmonic glass fifths rising subtly
    l = (
        0.35 * np.sin(2 * np.pi * (midi_hz(69) + 12.0 * (t / dur)) * t)
        + 0.25 * np.sin(2 * np.pi * midi_hz(76) * t)
        + 0.16 * np.sin(2 * np.pi * midi_hz(81) * t)
    ) * env * 0.09
    r = (
        0.35 * np.sin(2 * np.pi * (midi_hz(69) + 12.5 * (t / dur)) * t + 0.6)
        + 0.25 * np.sin(2 * np.pi * midi_hz(76) * 1.002 * t + 0.9)
        + 0.16 * np.sin(2 * np.pi * midi_hz(83) * t + 0.4)
    ) * env * 0.09
    return l.astype(np.float32), r.astype(np.float32)


def synth_eye_ignite() -> tuple[np.ndarray, np.ndarray]:
    dur = 3.8
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    sub = synth_sub_hit(98.0, 36.7, dur, gain=0.40)
    # Warm glass harmonic bell resolving to D major 9
    bell = (
        0.36 * np.sin(2 * np.pi * midi_hz(74) * t) * np.exp(-t / 1.9)
        + 0.24 * np.sin(2 * np.pi * midi_hz(78) * t) * np.exp(-t / 1.6)
        + 0.18 * np.sin(2 * np.pi * midi_hz(81) * t) * np.exp(-t / 1.4)
        + 0.14 * np.sin(2 * np.pi * midi_hz(88) * t) * np.exp(-t / 1.2)
    )
    attack = 1.0 - np.exp(-t / 0.015)
    l = sub * 0.85 + bell * attack * 0.22
    r = sub * 0.85 + np.roll(bell, int(SR * 0.011)) * attack * 0.22
    return l.astype(np.float32), r.astype(np.float32)


def stereo_reverb_ir(dur: float = 2.4, seed: int = 42) -> tuple[np.ndarray, np.ndarray]:
    rng = np.random.default_rng(seed)
    n = int(SR * dur)
    t = np.arange(n, dtype=np.float32) / SR
    decay = np.exp(-t / 0.62)
    ir_l = onepole_lp(rng.normal(0, 1, n).astype(np.float32) * decay, 2600.0)
    ir_r = onepole_lp(rng.normal(0, 1, n).astype(np.float32) * decay, 2500.0)
    # Suppress direct impulse; keep smooth tail
    ramp = np.clip(t / 0.025, 0.0, 1.0)
    ir_l *= ramp
    ir_r *= ramp
    ir_l /= max(np.sqrt(np.sum(ir_l * ir_l)), 1e-6)
    ir_r /= max(np.sqrt(np.sum(ir_r * ir_r)), 1e-6)
    return ir_l, ir_r


def convolve_fft(sig: np.ndarray, ir: np.ndarray) -> np.ndarray:
    size = 1 << int(np.ceil(np.log2(sig.shape[0] + ir.shape[0])))
    y = np.fft.irfft(np.fft.rfft(sig, size) * np.fft.rfft(ir, size), size)
    return y[: sig.shape[0]].astype(np.float32)


def load_cues(path: Path) -> dict:
    if not path.is_file():
        return dict(DEFAULT_CUES)
    raw = json.loads(path.read_text(encoding="utf-8"))
    out = dict(DEFAULT_CUES)
    for k, v in raw.items():
        if v is not None:
            out[k] = v
    return out


def as_float_list(val) -> list[float]:
    if isinstance(val, list):
        out = []
        for item in val:
            if isinstance(item, (int, float)):
                out.append(float(item))
            elif isinstance(item, dict) and isinstance(item.get("t"), (int, float)):
                out.append(float(item["t"]))
            elif isinstance(item, dict) and isinstance(item.get("sec"), (int, float)):
                out.append(float(item["sec"]))
        return out
    return []


def extract_cue(cues: dict, key: str, default: float) -> float:
    val = cues.get(key, default)
    if isinstance(val, (int, float)):
        return float(val)
    if isinstance(val, dict) and isinstance(val.get("sec"), (int, float)):
        return float(val["sec"])
    return default


def main() -> None:
    film_dir = Path(__file__).resolve().parent
    out_dir = film_dir / "out"
    out_dir.mkdir(parents=True, exist_ok=True)
    cues = load_cues(film_dir / "cues.json")
    dur = float(cues.get("duration", DEFAULT_DURATION))
    n = int(round(dur * SR))

    rng = np.random.default_rng(20261227)
    music_l = np.zeros(n, dtype=np.float32)
    music_r = np.zeros(n, dtype=np.float32)
    sfx_l = np.zeros(n, dtype=np.float32)
    sfx_r = np.zeros(n, dtype=np.float32)

    # Subtle warm room tone bed (Act I 35mm atmosphere)
    room = bandpass_fft(rng.normal(0, 1, n).astype(np.float32), 65.0, 280.0)
    t_all = np.arange(n, dtype=np.float32) / SR
    room_env = np.clip(t_all / 0.8, 0.0, 1.0) * np.where(t_all < 4.1, 0.018, 0.006)
    room_env *= np.clip((dur - t_all) / 1.5, 0.0, 1.0)
    music_l += room * room_env
    music_r += np.roll(room, 960) * room_env

    # Harmonic chord pads (Dm9 -> Bbmaj7 -> Fmaj7 -> Csus2 -> Gm9 -> Dmaj9)
    chords = [
        (0.0, 8.6, [38, 45, 50], 0.14, 1.4, 0.6),          # Deep D drone
        (8.5, 6.2, [38, 50, 57, 60, 64], 0.17, 0.8, 1.2),  # Dm9
        (14.5, 6.4, [34, 46, 53, 57, 62], 0.18, 0.8, 1.3), # Bbmaj7
        (20.5, 6.8, [41, 48, 52, 57, 64], 0.20, 0.9, 1.4), # Fmaj7
        (27.0, 6.4, [36, 48, 55, 57, 62], 0.20, 0.8, 1.4), # Csus2/6
        (33.0, 7.0, [38, 45, 50, 57, 60], 0.22, 0.5, 1.3), # Dm7 driven
        (39.8, 7.0, [34, 46, 53, 57, 60], 0.21, 0.7, 1.4), # Bbmaj9
        (46.5, 8.2, [43, 50, 53, 58, 62], 0.16, 0.9, 1.8), # Gm9 calm archival spread
        (54.5, 7.5, [38, 50, 57, 61, 66, 69], 0.23, 0.8, 2.2), # Dmaj9 resolution
    ]
    for t0, cdur, notes, gain, fi, fo in chords:
        pl, pr = synth_pad_chord([midi_hz(m) for m in notes], cdur, gain=gain, fade_in=fi, fade_out=fo)
        i0 = int(round(t0 * SR))
        cnt = min(pl.shape[0], max(0, n - i0))
        if cnt > 0:
            music_l[i0 : i0 + cnt] += pl[:cnt]
            music_r[i0 : i0 + cnt] += pr[:cnt]

    # Delicate felt-piano ostinato (Act II–IV, rests on Act I & final lockup)
    arp_patterns = [
        (8.8, 19.6, 0.42, [62, 69, 72, 69, 64, 69, 67, 65], 0.13),
        (20.6, 32.8, 0.38, [65, 69, 72, 76, 72, 69, 64, 67], 0.12),
        (33.2, 46.2, 0.34, [62, 69, 74, 72, 69, 65, 67, 72], 0.15),
        (47.0, 53.6, 0.65, [67, 70, 74, 69], 0.10),
    ]
    for t0, t1, step, pat, vel in arp_patterns:
        t_cur = t0
        k = 0
        while t_cur < t1:
            note = pat[k % len(pat)]
            accent = 1.15 if k % 4 == 0 else 0.82
            sig = synth_felt_piano(midi_hz(note), 1.65, vel=vel * accent, rng=rng)
            pan = -0.35 + 0.70 * ((k % 4) / 3.0)
            add_stereo(music_l, music_r, t_cur, sig, pan=pan, gain=1.0)
            t_cur += step
            k += 1

    # Subtle pulsing analog bass heart (Act IV benchmark confrontation: 33.0–46.4s)
    t_b = 33.0
    step_b = 0.68
    idx_b = 0
    while t_b < 46.3:
        bass_note = 38 if (idx_b // 4) % 2 == 0 else 34
        sig = synth_sub_hit(midi_hz(bass_note) * 1.15, midi_hz(bass_note), 0.42, gain=0.19)
        add_stereo(music_l, music_r, t_b, sig, pan=0.0, gain=1.0)
        t_b += step_b
        idx_b += 1

    # Cue-locked mechanical & optical foley
    title_drop = extract_cue(cues, "title_drop", 4.2)
    add_stereo(sfx_l, sfx_r, title_drop, synth_sub_hit(90.0, 36.7, 1.8, gain=0.44), 0.0, 1.0)
    add_stereo(music_l, music_r, title_drop, synth_felt_piano(midi_hz(50), 2.8, vel=0.22, rng=rng), -0.1, 1.0)

    for idx, t_click in enumerate(as_float_list(cues.get("bayonet_clicks")) or DEFAULT_CUES["bayonet_clicks"]):
        add_stereo(sfx_l, sfx_r, t_click, synth_bayonet_click(rng, pitch_mul=0.94 + 0.07 * idx), -0.25 + 0.25 * idx, 0.92)

    for key, def_t in (("paper_flash_1", 18.2), ("paper_flash_2", 46.5)):
        add_stereo(sfx_l, sfx_r, extract_cue(cues, key, def_t), synth_paper_snap(rng), 0.0, 0.85)

    prism_t = extract_cue(cues, "prism_in", 20.5)
    pl, pr = synth_prism_sweep(2.8)
    i0 = int(round(prism_t * SR))
    cnt = min(pl.shape[0], max(0, n - i0))
    if cnt > 0:
        sfx_l[i0 : i0 + cnt] += pl[:cnt]
        sfx_r[i0 : i0 + cnt] += pr[:cnt]

    for idx, t_cut in enumerate(as_float_list(cues.get("studio_cuts")) or DEFAULT_CUES["studio_cuts"]):
        add_stereo(sfx_l, sfx_r, t_cut, synth_bayonet_click(rng, pitch_mul=1.18), 0.15 if idx % 2 else -0.15, 0.42)

    tick_notes = [62, 65, 69, 74]
    for idx, t_tick in enumerate(as_float_list(cues.get("bench_ticks")) or DEFAULT_CUES["bench_ticks"]):
        add_stereo(sfx_l, sfx_r, t_tick, synth_bar_tick(midi_hz(tick_notes[idx % len(tick_notes)]) * 1.5), -0.2 + 0.13 * idx, 0.72)

    # Final ember-eye ignition
    eye_t = extract_cue(cues, "eye_ignite", 56.6)
    el, er = synth_eye_ignite()
    i0 = int(round(eye_t * SR))
    cnt = min(el.shape[0], max(0, n - i0))
    if cnt > 0:
        sfx_l[i0 : i0 + cnt] += el[:cnt]
        sfx_r[i0 : i0 + cnt] += er[:cnt]

    # Lush stereo convolution reverb on music + subtle send on SFX
    ir_l, ir_r = stereo_reverb_ir(2.2)
    wet_ml = convolve_fft(music_l, ir_l)
    wet_mr = convolve_fft(music_r, ir_r)
    wet_sl = convolve_fft(sfx_l, ir_l)
    wet_sr = convolve_fft(sfx_r, ir_r)

    mix_l = 0.74 * music_l + 0.34 * wet_ml + 0.88 * sfx_l + 0.18 * wet_sl
    mix_r = 0.74 * music_r + 0.34 * wet_mr + 0.88 * sfx_r + 0.18 * wet_sr

    # Clean master fade-in (0.2s) & tail fade-out (1.6s) + gentle analog saturation
    fade_in = np.clip(t_all / 0.2, 0.0, 1.0)
    fade_out = np.clip((dur - t_all) / 1.6, 0.0, 1.0)
    env_m = fade_in * (fade_out * fade_out * (3.0 - 2.0 * fade_out))
    mix_l = np.tanh(mix_l * env_m * 1.08) * 0.92
    mix_r = np.tanh(mix_r * env_m * 1.08) * 0.92

    stereo = np.stack([mix_l, mix_r], axis=1)
    pcm = np.clip(stereo * 32767.0, -32767.0, 32767.0).astype("<i2")

    raw_wav = out_dir / "score_raw.wav"
    with wave.open(str(raw_wav), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())

    master_wav = out_dir / "score_master.wav"
    subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-y",
            "-i",
            str(raw_wav),
            "-af",
            "loudnorm=I=-14:TP=-1.5:LRA=9",
            "-ar",
            str(SR),
            "-ac",
            "2",
            str(master_wav),
        ],
        check=True,
    )
    print(f"wrote {raw_wav} ({raw_wav.stat().st_size // 1024} KB)")
    print(f"wrote {master_wav} ({master_wav.stat().st_size // 1024} KB)")


if __name__ == "__main__":
    main()
