<script lang="ts">
  import type { TelemetryResponse } from '../lib/types';

  let {
    live,
    telemetry,
  }: {
    live: boolean;
    telemetry: TelemetryResponse;
  } = $props();

  let gearLabel = $derived(
    telemetry.autogear.gpu
      ? `AutoGear ${telemetry.autogear.gpu}`
      : telemetry.autogear.avx512
        ? 'AutoGear CPU AVX-512'
        : telemetry.autogear.avx2
          ? 'AutoGear CPU AVX2'
          : telemetry.autogear.neon
            ? 'AutoGear CPU NEON'
            : 'AutoGear CPU',
  );

  let tokPerSec = $derived(
    telemetry.last_decode ? `${telemetry.last_decode.tok_per_sec.toFixed(1)} tok/s` : 'Idle',
  );

  let tjLabel = $derived(
    telemetry.last_decode && telemetry.last_decode.tokenjump_pct > 0
      ? `TokenJump ${telemetry.last_decode.tokenjump_pct.toFixed(1)}%`
      : 'TokenJump ready',
  );

  let pfLabel = $derived(
    telemetry.last_decode?.prefix_freeze_hit ? 'PrefixFreeze HIT' : 'PrefixFreeze warm',
  );
</script>

<footer class="telemetry mono" aria-label="Runtime telemetry">
  <div class="group">
    <span class="status">
      <span class={['dot', live && 'live']}></span>
      <span>{live ? 'Live' : 'Preview mode'}</span>
    </span>
    <span class="sep">·</span>
    <span>LFM3-1.7B Q4_K_M</span>
    <span class="sep hide-sm">·</span>
    <span class="hide-sm">RSS {telemetry.rss_mib.toLocaleString('en-US')} MiB</span>
    <span class="sep hide-sm">·</span>
    <span class="hide-sm">{tokPerSec}</span>
    <span class="sep hide-md">·</span>
    <span class="hide-md">{tjLabel}</span>
    <span class="sep hide-md">·</span>
    <span class="hide-md">{pfLabel}</span>
  </div>
  <div class="group right hide-sm">
    <span>{gearLabel}</span>
    <span class="sep">·</span>
    <span>Air-gapped · 127.0.0.1</span>
  </div>
</footer>

<style>
  .telemetry {
    height: var(--telemetry-height);
    min-height: var(--telemetry-height);
    padding: 0 var(--space-4);
    background: var(--bg-rail);
    border-top: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    font-size: 12px;
    line-height: 16px;
    color: var(--text-muted);
    overflow: hidden;
    white-space: nowrap;
  }

  .group {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .right {
    flex-shrink: 0;
  }

  .status {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    color: var(--text-secondary);
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 9999px;
    background: var(--text-muted);
  }

  .dot.live {
    background: var(--positive);
  }

  .sep {
    color: var(--border-strong);
  }

  @media (max-width: 1080px) {
    .hide-md {
      display: none;
    }
  }

  @media (max-width: 720px) {
    .hide-sm {
      display: none;
    }
  }
</style>
