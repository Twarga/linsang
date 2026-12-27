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
    telemetry.last_decode ? `${telemetry.last_decode.tok_per_sec.toFixed(2)} tok/s` : 'Idle',
  );

  let tjLabel = $derived(
    telemetry.last_decode && telemetry.last_decode.tokenjump_pct > 0
      ? `TokenJump ${telemetry.last_decode.tokenjump_pct.toFixed(1)}%`
      : 'TokenJump ready',
  );

  let pfLabel = $derived(
    telemetry.last_decode?.prefix_freeze_hit ? 'PrefixFreeze hit' : 'PrefixFreeze idle',
  );
</script>

<footer class="mono">
  <span class={{ 'ok-line': live }}>{live ? 'linsangd online' : 'Preview mode'}</span>
  <span>{gearLabel}</span><span>{telemetry.autogear.threads} threads</span>
  <span>Peak {telemetry.hwm_mib.toLocaleString('en-US')} MiB</span>
  <span>{pfLabel}</span><span>{tjLabel}</span><strong>{tokPerSec}</strong>
</footer>

<style>
  footer {
    height: 28px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 20px;
    white-space: nowrap;
    overflow: auto;
    scrollbar-width: none;
    background: var(--bg-rail);
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 11px;
  }
  span:nth-child(4) {
    margin-right: auto;
  }
  strong {
    color: var(--text-primary);
  }
</style>
