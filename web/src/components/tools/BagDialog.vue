<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { BagChanges, BagError } from '@/api/bag'
import { bagCounts, bagLeftOut, bagStopLines, bagStopText, bagStopTitle, oldSavesText } from '@/lib/bag'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Modal from '@/components/ui/Modal.vue'
import { Check, Loader2 } from 'lucide-vue-next'

/** A bag about to be unpacked, being unpacked, and what became of it. */
const props = defineProps<{
  step: 'preview' | 'applying' | 'done' | 'stopped'
  changes: BagChanges
  stop?: BagError | null
}>()
const emit = defineEmits<{ apply: []; close: [] }>()

const { t } = useI18n()
const counts = computed(() => bagCounts(props.changes))
const leftOut = computed(() => bagLeftOut(props.changes))
const nothing = computed(() => props.step === 'preview' && !counts.value.length && !props.changes.played)
const replaced = computed(() =>
  [...props.changes.saves_replaced].sort((a, b) => a.name.localeCompare(b.name) || a.platform.localeCompare(b.platform)),
)
const title = computed(() => {
  if (props.step === 'stopped' && props.stop) return bagStopTitle(props.stop)
  return t(`tools.bag.${nothing.value ? 'nothing' : props.step}Title`)
})

function close() {
  if (props.step !== 'applying') emit('close')
}
</script>

<template>
  <!-- One dialog a step: each has the focus when it comes, and is read out. -->
  <Modal :key="props.step" :title="title" @close="close">
    <p v-if="nothing" class="text-sm text-foreground/80">{{ $t('tools.bag.nothingBody') }}</p>

    <div v-if="props.step === 'applying'" role="status" class="flex items-start gap-3 text-sm">
      <Loader2 class="mt-0.5 h-4 w-4 shrink-0 animate-spin" />
      <span>{{ $t('tools.bag.applying') }}</span>
    </div>

    <template v-if="props.step === 'stopped' && props.stop?.stopped">
      <ErrorNote>{{ bagStopText(props.stop) }}</ErrorNote>
      <p v-for="line in bagStopLines(props.stop)" :key="line" class="text-sm">{{ line }}</p>
    </template>

    <template v-if="props.step === 'preview' || props.step === 'done'">
      <div v-if="counts.length || props.changes.played" class="grid shrink-0 gap-2 text-sm">
        <dl v-if="counts.length" class="grid gap-2">
          <div v-for="{ key, n } in counts" :key="key" class="flex justify-between gap-4">
            <dt class="text-muted-foreground">{{ $t(`tools.bag.count.${key}`) }}</dt>
            <dd class="font-medium tabular-nums">{{ n }}</dd>
          </div>
        </dl>
        <p v-if="props.changes.played" class="text-muted-foreground">{{ $t('tools.bag.played') }}</p>
      </div>
      <p v-if="props.step === 'preview' && props.changes.settings_replaced" class="shrink-0 text-sm text-foreground/80">
        {{ $t('tools.bag.restartSoon') }}
      </p>
      <p v-if="props.step === 'preview' && props.changes.collections_merged" class="shrink-0 text-sm text-foreground/80">
        {{ $t('tools.bag.keepCollectionOrder') }}
      </p>
      <template v-if="props.step === 'preview' && replaced.length">
        <div class="shrink-0 space-y-1">
          <h3 class="text-sm font-semibold">{{ $t('tools.bag.replacedTitle', replaced.length) }}</h3>
          <p class="text-sm text-foreground/80">{{ oldSavesText(replaced) }}</p>
        </div>
        <ul
          tabindex="0"
          :aria-label="$t('tools.bag.replacedList')"
          :class="replaced.length > 3 ? 'min-h-24' : 'shrink-0'"
          class="more-below max-h-80 divide-y divide-border overflow-y-auto rounded-lg border border-border px-3 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <li v-for="game in replaced" :key="`${game.platform}/${game.name}`" class="flex justify-between gap-4 py-2">
            <span class="min-w-0 break-words">{{ game.name }}</span>
            <span class="shrink-0 text-muted-foreground">{{ game.platform }}</span>
          </li>
        </ul>
      </template>
      <p v-for="line in leftOut" :key="line" class="shrink-0 text-sm text-muted-foreground">{{ line }}</p>
      <div v-if="props.step === 'done'" role="status" class="flex items-start gap-3 text-sm">
        <Check class="mt-0.5 h-4 w-4 shrink-0" />
        <span>{{ $t(props.changes.settings_replaced ? 'tools.bag.doneRestart' : 'tools.bag.doneNext') }}</span>
      </div>
    </template>

    <template #footer>
      <template v-if="(props.step === 'preview' && !nothing) || props.step === 'applying'">
        <Button variant="ghost" :disabled="props.step === 'applying'" @click="close">{{ $t('common.cancel') }}</Button>
        <Button :disabled="props.step === 'applying'" @click="emit('apply')">
          {{ $t('tools.bag.confirm') }}
        </Button>
      </template>
      <Button v-else @click="close">{{ $t('common.close') }}</Button>
    </template>
  </Modal>
</template>

<style scoped>
/* A glow at the bottom while the list goes on: the first layer, which scrolls along, hides it at the end. */
.more-below {
  background:
    linear-gradient(var(--color-surface-sunken), var(--color-surface-sunken)) bottom / 100% 3rem no-repeat local,
    linear-gradient(transparent, color-mix(in srgb, var(--color-foreground) 18%, transparent)) bottom / 100% 3rem no-repeat scroll,
    var(--color-surface-sunken);
}
</style>
