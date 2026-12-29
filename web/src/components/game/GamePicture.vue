<script setup lang="ts">
import { ref, watch } from 'vue'
import type { GameRef } from '@/api/client'
import { readPictures, type Pictures } from '@/api/pictures'
import { regionText, sourceText } from '@/lib/pictureOrigin'
import PicturesDialog from '@/components/game/PicturesDialog.vue'
import Button from '@/components/ui/Button.vue'

/** Where the picture of the game comes from. `picture` changes with it. */
const props = defineProps<{ game: GameRef; name: string; picture: string }>()
const emit = defineEmits<{ changed: [] }>()
const all = ref<Pictures | null>(null)
const choosing = ref(false)

watch(() => [props.game.rom, props.picture], async () => {
  const asked = props.picture
  // A console that says nothing leaves the line out: the dialog says what failed.
  const read = await readPictures(props.game).catch(() => null)
  if (asked === props.picture) all.value = read
}, { immediate: true })
</script>

<template>
  <section class="mt-6 flex flex-wrap items-center justify-between gap-3" :aria-label="$t('pictures.title')">
    <p v-if="all" class="min-w-0 break-words text-sm text-muted-foreground">
      <template v-if="all.current">
        {{ $t('pictures.origin', { source: sourceText(all.current.source) }) }}<br />
        {{ $t('pictures.region', { region: regionText(all.current) }) }}
      </template>
      <template v-else>{{ $t('pictures.none') }}</template>
    </p>
    <Button variant="outline" @click="choosing = true">{{ $t(all && !all.current ? 'pictures.chooseFirst' : 'pictures.choose') }}</Button>
    <PicturesDialog v-if="choosing" :game="game" :name="name" @changed="emit('changed')" @close="choosing = false" />
  </section>
</template>
