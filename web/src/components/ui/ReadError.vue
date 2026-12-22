<script setup lang="ts">
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'

/** What could not be read from the console, and a button to read it again. */
defineEmits<{ retry: [] }>()
</script>

<template>
  <div class="flex flex-wrap items-center gap-3">
    <ErrorNote class="min-w-0 flex-1 basis-64"><slot /></ErrorNote>
    <Button variant="outline" @click="$emit('retry')">{{ $t('common.retry') }}</Button>
  </div>
</template>
