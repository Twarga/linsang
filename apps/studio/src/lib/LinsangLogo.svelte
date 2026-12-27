<script lang="ts">
  let { size = 24 }: { size?: number } = $props();
</script>

<svg
  viewBox="0 0 32 32"
  width={size}
  height={size}
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  aria-hidden="true"
>
  <path
    d="M2.5 21.5C5.5 21.5 7.2 19.8 8.8 17.5L10.6 18.9C8.6 21.8 6.2 23.8 2.5 23.8V21.5Z"
    fill="currentColor"
    opacity="0.55"
  />
  <path
    d="M9.6 15.8C11.4 13.4 13.4 11.8 15.6 11.0L13.2 17.4L9.8 24.0H7.1L10.8 17.2L9.6 15.8Z"
    fill="currentColor"
  />
  <path
    d="M16.9 10.6C18.6 10.2 20.3 10.1 21.9 10.3L19.2 16.7C17.6 16.6 16.1 16.8 14.6 17.2L16.9 10.6Z"
    fill="currentColor"
  />
  <path
    d="M23.2 10.5L25.0 9.0L25.8 10.6L29.5 12.2L26.8 14.4L23.6 13.9L22.0 16.9L26.4 24.0H23.4L19.8 17.6L23.2 10.5Z"
    fill="currentColor"
  />
  <circle cx="25.8" cy="11.9" r="1.05" fill="var(--accent, #D9643A)" />
</svg>
