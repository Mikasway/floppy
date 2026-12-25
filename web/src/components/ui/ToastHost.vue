<script setup lang="ts">
import { toastState } from '@/lib/toast'
import { onScreen } from '@/components/ui/Modal.vue'
import { Loader2 } from 'lucide-vue-next'
</script>

<template>
  <!-- In the open dialog: its veil is over all the rest. At the top there: its buttons are at the bottom. -->
  <Teleport :to="onScreen ?? 'body'" :disabled="!onScreen">
    <Transition
      enter-active-class="transition-opacity duration-200"
      enter-from-class="opacity-0"
      leave-active-class="transition-opacity duration-200"
      leave-to-class="opacity-0"
    >
      <div
        v-if="toastState.message"
        role="status"
        class="fixed left-1/2 z-50 flex w-max max-w-[calc(100vw-2rem)] -translate-x-1/2 items-center gap-2.5 rounded-lg border border-border bg-card px-4 py-2.5 text-sm font-medium shadow-lg shadow-black/40"
        :class="onScreen ? 'top-6' : 'bottom-6'"
      >
        <Loader2 v-if="toastState.working" class="h-4 w-4 shrink-0 animate-spin text-muted-foreground" />
        {{ toastState.message }}
      </div>
    </Transition>
  </Teleport>
</template>
