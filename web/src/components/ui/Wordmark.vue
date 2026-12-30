<script setup lang="ts">
// The console's own mark (card/System/bootlogo.bmp), square for square: size it by whole
// multiples of its grid (66x21 in a row, 41x31 stacked) so every square stays sharp.
const props = defineProps<{ stacked?: boolean }>()
</script>

<template>
  <svg
    role="img"
    aria-label="Floppy"
    shape-rendering="crispEdges"
    :viewBox="props.stacked ? '-10 0 41 31' : '0 0 66 21'"
  >
    <path fill="#417176" d="M2 18h1v1h-1zM18 18h1v1h-1zM1 0h3v10h-3zM17 0h1v10h-1zM0 1h1v19h-1zM18 1h1v17h-1zM19 2h1v16h-1zM20 3h1v17h-1zM4 8h13v2h-13zM1 10h2v8h-2zM3 16h15v2h-15zM3 18h10v2h-10zM14 18h1v2h-1zM16 18h1v2h-1zM1 19h2v1h-2zM13 19h1v1h-1zM15 19h1v1h-1zM17 19h3v1h-3z" />
    <path fill="#2b525a" d="M4 0h1v8h-1zM16 0h1v8h-1zM5 7h11v1h-11zM1 20h19v1h-19z" />
    <path fill="#f7edd0" d="M5 0h11v1h-11zM5 1h7v6h-7zM14 1h2v6h-2zM12 6h2v1h-2zM4 9h13v1h-13zM3 10h15v6h-15z" />
    <path fill="#0d1424" d="M12 1h2v5h-2zM1 18h1v1h-1zM19 18h1v1h-1z" />
    <path fill="#f6a91e" d="M13 18h1v1h-1zM15 18h1v1h-1zM17 18h1v1h-1z" />
    <path
      fill="#f7edd0"
      :transform="props.stacked ? 'translate(-10 24)' : 'translate(25 7)'"
      d="M0 0h6v2h-6zM7 0h2v7h-2zM15 0h4v2h-4zM21 0h5v2h-5zM28 0h5v2h-5zM35 0h2v3h-2zM39 0h2v3h-2zM14 1h1v5h-1zM19 1h1v5h-1zM26 1h1v3h-1zM33 1h1v3h-1zM0 2h2v5h-2zM15 2h1v5h-1zM18 2h1v5h-1zM21 2h2v5h-2zM25 2h1v3h-1zM28 2h2v5h-2zM32 2h1v3h-1zM37 2h2v5h-2zM2 3h3v1h-3zM23 3h2v2h-2zM30 3h2v2h-2zM36 3h1v1h-1zM39 3h1v1h-1zM9 5h4v2h-4zM16 5h2v2h-2z"
    />
  </svg>
</template>
