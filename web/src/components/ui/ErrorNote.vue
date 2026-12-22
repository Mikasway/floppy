<script setup lang="ts">
import { TriangleAlert } from 'lucide-vue-next'
</script>

<template>
  <div
    class="flex items-start gap-3 rounded-lg border border-destructive/50 bg-destructive/10 px-4 py-3 text-sm text-foreground"
    role="alert"
  >
    <TriangleAlert class="h-4 w-4 mt-0.5 shrink-0 text-destructive" />
    <span class="min-w-0 break-words"><slot /></span>
  </div>
</template>
