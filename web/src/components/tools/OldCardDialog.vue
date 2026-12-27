<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import type { BagChanges, BagError, BagPreview } from '@/api/bag'
import { bagCounts, bagLeftOut, bagStopLines, bagStopText, bagStopTitle } from '@/lib/bag'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import Modal from '@/components/ui/Modal.vue'
import { Check, Loader2 } from 'lucide-vue-next'

/** What an old card brings, the one choice it leaves to the user, and what became of it. */
const props = defineProps<{
  step: 'preview' | 'applying' | 'done' | 'stopped'
  changes: BagChanges & Partial<BagPreview>
  stop?: BagError | null
}>()
/** `keep`: the console keeps its own saves. */
const emit = defineEmits<{ apply: [keep: boolean]; close: [] }>()

const { t } = useI18n()
const choiceId = useId()
const keep = ref(true)

const differ = computed(() =>
  [...props.changes.saves_replaced].sort((a, b) => a.name.localeCompare(b.name) || a.platform.localeCompare(b.platform)),
)
// In the preview, the choice says how many saves differ.
const counts = computed(() => bagCounts(props.changes).filter(({ key }) => props.step !== 'preview' || key !== 'savesReplaced'))
/** Whether anything changes with the saves of the console kept. */
const brings = computed(() => counts.value.length > 0 || !!props.changes.played)
const nothing = computed(() => props.step === 'preview' && !brings.value && !differ.value.length)
const noRoom = computed(() => props.changes.room_for_all === false)
/** To the user, what the page and the console left out are the same files. */
const leftOut = computed(() => {
  const { ignored, skipped = 0 } = props.changes
  return bagLeftOut({ ...props.changes, ignored: 0, skipped: ignored + skipped }, 'oldCard')
})
const title = computed(() => {
  if (props.step === 'stopped' && props.stop) return bagStopTitle(props.stop, 'oldCard')
  return t(`tools.oldCard.${nothing.value ? 'nothing' : props.step}Title`)
})

function close() {
  if (props.step !== 'applying') emit('close')
}
</script>

<template>
  <!-- One dialog a step: each has the focus when it comes, and is read out. Dark for the browser too:
       it would fill the circle that is not chosen in white. -->
  <Modal :key="props.step" :title="title" class="scheme-dark" @close="close">
    <p v-if="nothing" class="text-sm text-foreground/80">{{ $t('tools.oldCard.nothingBody') }}</p>

    <div v-if="props.step === 'applying'" role="status" class="flex items-start gap-3 text-sm">
      <Loader2 class="mt-0.5 h-4 w-4 shrink-0 animate-spin" />
      <span>{{ $t('tools.oldCard.applying') }}</span>
    </div>

    <template v-if="props.step === 'stopped' && props.stop?.stopped">
      <ErrorNote>{{ bagStopText(props.stop, 'oldCard') }}</ErrorNote>
      <p v-for="line in bagStopLines(props.stop, 'oldCard')" :key="line" class="text-sm">{{ line }}</p>
    </template>

    <template v-if="props.step === 'preview' || props.step === 'done'">
      <div v-if="brings" class="grid shrink-0 gap-2 text-sm">
        <dl v-if="counts.length" class="grid gap-2">
          <div v-for="{ key, n } in counts" :key="key" class="flex justify-between gap-4">
            <dt class="text-muted-foreground">{{ $t(`tools.bag.count.${key}`) }}</dt>
            <dd class="font-medium tabular-nums">{{ n }}</dd>
          </div>
        </dl>
        <p v-if="props.changes.played" class="text-muted-foreground">{{ $t('tools.bag.played') }}</p>
      </div>
      <fieldset v-if="props.step === 'preview' && differ.length" class="grid shrink-0 gap-2 text-sm">
        <legend class="mb-2 font-semibold">{{ $t('tools.oldCard.choice', differ.length) }}</legend>
        <label
          v-for="mine in [true, false]"
          :key="String(mine)"
          class="flex items-start gap-3 rounded-lg border px-3 py-2.5"
          :class="[keep === mine ? 'border-primary bg-muted' : 'border-border', !mine && noRoom ? 'opacity-50' : 'cursor-pointer']"
        >
          <input v-model="keep" type="radio" :name="choiceId" :value="mine" :disabled="!mine && noRoom" class="mt-0.5 h-4 w-4 shrink-0 accent-primary" />
          <span class="min-w-0">
            <span class="block font-medium">{{ $t(mine ? 'tools.oldCard.keep' : 'tools.oldCard.take', differ.length) }}</span>
            <span class="text-muted-foreground">
              {{ $t(mine ? 'tools.oldCard.keepNote' : noRoom ? 'tools.oldCard.takeNoRoom' : 'tools.oldCard.takeNote', differ.length) }}
            </span>
          </span>
        </label>
      </fieldset>
      <p v-if="props.changes.saves_without_game" class="shrink-0 text-sm text-muted-foreground">
        {{ $t('tools.oldCard.withoutGame', props.changes.saves_without_game) }}
      </p>
      <p v-for="line in leftOut" :key="line" class="shrink-0 text-sm text-muted-foreground">{{ line }}</p>
      <div v-if="props.step === 'preview' && differ.length" class="shrink-0 space-y-2 text-sm">
        <h3 class="font-semibold">{{ $t('tools.oldCard.games', differ.length) }}</h3>
        <ul class="divide-y divide-border rounded-lg border border-border bg-surface-sunken px-3">
          <li v-for="game in differ" :key="`${game.platform}/${game.name}`" class="flex justify-between gap-4 py-2">
            <span class="min-w-0 break-words">{{ game.name }}</span>
            <span class="shrink-0 text-muted-foreground">{{ game.platform }}</span>
          </li>
        </ul>
      </div>
      <p v-if="props.step === 'done' && props.changes.saves_kept?.length" class="shrink-0 text-sm text-muted-foreground">
        {{ $t('tools.oldCard.kept', props.changes.saves_kept.length) }}
      </p>
      <div v-if="props.step === 'done'" role="status" class="flex items-start gap-3 text-sm">
        <Check class="mt-0.5 h-4 w-4 shrink-0" />
        <span>{{ $t('tools.oldCard.doneNext') }}</span>
      </div>
    </template>

    <template #footer>
      <template v-if="(props.step === 'preview' && !nothing) || props.step === 'applying'">
        <Button variant="ghost" :disabled="props.step === 'applying'" @click="close">{{ $t('common.cancel') }}</Button>
        <!-- With nothing to add and the saves of the console kept, there is nothing to do. -->
        <Button :disabled="props.step === 'applying' || (keep && !brings)" @click="emit('apply', keep)">
          {{ $t('tools.oldCard.confirm') }}
        </Button>
      </template>
      <Button v-else @click="close">{{ $t('common.close') }}</Button>
    </template>
  </Modal>
</template>
