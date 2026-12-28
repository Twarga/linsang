<script lang="ts">
  let { size = 22 }: { size?: number } = $props();
</script>

<svg width={size} height={size} aria-hidden="true" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="currentColor">
  <g fill="none" stroke="currentColor" stroke-width="7">
    <path transform="rotate(0 32 32)" d="M9.07 16.52a28 28 0 0 1 45.86 0"/>
    <path transform="rotate(120 32 32)" d="M9.07 16.52a28 28 0 0 1 45.86 0"/>
    <path transform="rotate(240 32 32)" d="M9.07 16.52a28 28 0 0 1 45.86 0"/>
  </g>
  <path fill-rule="evenodd" d="M32 11a21 21 0 1 1 0 42 21 21 0 1 1 0-42Zm0 2Q17 32 32 51q15-19 0-38Z"/>
  <circle cx="32" cy="4" r="4" fill="var(--accent, #E84C22)"/>
</svg>
