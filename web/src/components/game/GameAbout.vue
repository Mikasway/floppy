<script setup lang="ts">
import { onMounted, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { refusalOf, StaleListError, type GameRef } from '@/api/client'
import { deleteAbout, readAbout } from '@/api/library'
import { confirm } from '@/lib/confirm'
import { uploadErrorText } from '@/lib/uploadError'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import { Trash2 } from 'lucide-vue-next'

/** What the game is about, brought over from a library. Plain text, whatever is written in it. */
const props = defineProps<{ game: GameRef; name: string }>()
const emit = defineEmits<{ changed: [] }>()
const { t } = useI18n()
const titleId = useId()
const text = ref('')
const error = ref('')

/** The page is left for a refused PIN, or for a list that changed: each says why. */
const said = (e: unknown) => !!refusalOf(e) || e instanceof StaleListError

onMounted(async () => {
  try {
    text.value = await readAbout(props.game)
  } catch (e) {
    if (!said(e)) error.value = t('game.aboutLoadFailed')
  }
})

async function onDelete() {
  const ok = await confirm({
    title: t('game.aboutDeleteTitle'),
    body: t('game.aboutDeleteBody', { name: props.name }),
    confirmLabel: t('common.delete'),
    destructive: true,
  })
  if (!ok) return
  error.value = ''
  try {
    await deleteAbout(props.game)
    emit('changed')
  } catch (e) {
    if (!said(e)) error.value = uploadErrorText(e, t('game.aboutDeleteFailed'))
  }
}
</script>

<template>
  <section v-if="text || error" class="mt-6 space-y-2" :aria-labelledby="titleId">
    <div class="flex items-center justify-between gap-3">
      <h2 :id="titleId" class="text-lg font-bold">{{ $t('game.about') }}</h2>
      <Button v-if="text" variant="ghost" size="icon" :aria-label="$t('game.aboutDelete')" :title="$t('game.aboutDelete')" @click="onDelete">
        <Trash2 class="h-4 w-4" />
      </Button>
    </div>
    <ErrorNote v-if="error">{{ error }}</ErrorNote>
    <p v-if="text" class="max-w-prose whitespace-pre-line break-words text-sm text-foreground/80">{{ text }}</p>
  </section>
</template>
