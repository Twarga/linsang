<script lang="ts">
  import { Cpu, Activity } from 'lucide-svelte';
  import type { TelemetryResponse } from '../lib/types';
  let { live, telemetry }: { live: boolean; telemetry: TelemetryResponse } = $props();
</script>
<footer class="mono">
  <Activity size={13}/>{live?'Local daemon':'Preview'}
  <span>LiquidAI/LFM3-1.7B Q4_K_M</span><span>1.05 GB</span>
  <div></div><Cpu size={13}/>{live?telemetry.autogear.gpu || 'CPU':'i7-10610U · 0 GPU'}
  <span>{telemetry.last_decode?.tok_per_sec.toFixed(2) ?? '—'} tok/s</span>
  <span>HWM {telemetry.hwm_mib.toLocaleString('en-US')} MiB</span>
  <span>PrefixFreeze 3.21x</span><span>TokenJump 5.3–31.1%</span>
</footer>
<style>
  footer {
    display: flex;
    align-items: center;
    padding: 0 15px;
    gap: 10px;
    background: var(--deck);
    border-top: 1px solid var(--line);
    font-size: 10px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
  }
  div {
    flex: 1;
  }
  span {
    padding-left: 12px;
    border-left: 1px solid var(--line);
  }
  @media (max-width: 950px) {
    span:nth-last-child(-n + 3) {
      display: none;
    }
  }
  @media (max-width: 650px) {
    span:first-of-type,
    span:nth-of-type(2) {
      display: none;
    }
  }
</style>
