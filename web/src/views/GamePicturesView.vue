<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { getGames, request, type GameRef, type GameRow } from '@/api/client'
import { accepted } from '@/api/refusal'
import PicturesDialog from '@/components/game/PicturesDialog.vue'

/** The pictures of every console's games: only the handhelds' have a page of their own. */
const platforms = ref<{ tag: string; name: string }[]>([])
const tag = ref('')
const games = ref<GameRow[]>([])
const search = ref('')
const loading = ref(true)
const failed = ref(false)
const chosen = ref<GameRef & { name: string }>()

const shown = computed(() => {
  const wanted = search.value.trim().toLocaleLowerCase()
  return games.value.filter((game) => game.displayName.toLocaleLowerCase().includes(wanted))
})

onMounted(async () => {
  try {
    platforms.value = (await (await accepted(await request('/api/game-batch'))).json()).platforms
    tag.value = platforms.value[0]?.tag ?? ''
  } catch {
    failed.value = true
  }
  if (!tag.value) loading.value = false
})

watch(tag, async (asked) => {
  games.value = []
  loading.value = true
  failed.value = false
  try {
    const list = await getGames(asked)
    if (asked === tag.value) games.value = list.games
  } catch {
    if (asked === tag.value) failed.value = true
  } finally {
    if (asked === tag.value) loading.value = false
  }
})
</script>

<template>
  <main class="mx-auto w-full max-w-4xl space-y-5 p-4 sm:p-8">
    <RouterLink :to="{ name: 'dashboard', params: { tab: 'tools' } }" class="inline-flex min-h-11 items-center text-sm text-muted-foreground hover:text-foreground">
      {{ $t('dashboard.tabTools') }}
    </RouterLink>
    <h1 class="text-2xl font-bold sm:text-3xl">{{ $t('pictures.tool.title') }}</h1>
    <div v-if="platforms.length" class="grid gap-3 sm:grid-cols-2">
      <label class="grid gap-1">
        <span>{{ $t('pictures.tool.console') }}</span>
        <select v-model="tag" class="min-h-11 rounded-lg border border-border bg-card px-2">
          <option v-for="one in platforms" :key="one.tag" :value="one.tag">{{ one.name }}</option>
        </select>
      </label>
      <label class="grid gap-1">
        <span>{{ $t('pictures.tool.search') }}</span>
        <input v-model="search" type="search" class="min-h-11 rounded-lg border border-border bg-card px-2">
      </label>
    </div>
    <p v-if="loading" role="status">{{ $t('common.loading') }}</p>
    <p v-else-if="failed" role="status">{{ $t('pictures.tool.loadFailed') }}</p>
    <p v-else-if="!shown.length" role="status">{{ $t('pictures.tool.noGame') }}</p>
    <ul v-else class="divide-y divide-border rounded-xl border border-border bg-card">
      <li v-for="game in shown" :key="game.rom">
        <button
          type="button"
          class="flex min-h-11 w-full cursor-pointer items-center justify-between gap-3 px-4 py-2 text-left hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
          @click="chosen = { tag, id: game.id, rom: game.rom, name: game.displayName }"
        >
          <span class="min-w-0 break-words">{{ game.displayName }}</span>
          <span v-if="!game.hasArt" class="shrink-0 text-sm text-muted-foreground">{{ $t('pictures.none') }}</span>
        </button>
      </li>
    </ul>
    <PicturesDialog
      v-if="chosen"
      :game="chosen"
      :name="chosen.name"
      @changed="games.forEach((game) => { if (game.rom === chosen?.rom) game.hasArt = true })"
      @close="chosen = undefined"
    />
  </main>
</template>
