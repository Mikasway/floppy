<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { request } from '@/api/client'

interface BiosRequirement {
  condition: 'fds' | 'geolith' | 'fbneo' | 'nodosumi'
  anyOf: string[]
  folder: string
  present: string[]
}

interface PlatformFormats {
  tag: string
  name: string
  extensions: string[]
  cartridgeZip: boolean
  bios: BiosRequirement[]
}

const platforms = ref<PlatformFormats[] | null>(null)
const failed = ref(false)

onMounted(async () => {
  try {
    const response = await request('/api/readable-formats', undefined, true)
    if (!response.ok) throw new Error('Could not read formats')
    platforms.value = (await response.json()).platforms
  } catch {
    failed.value = true
  }
})
</script>

<template>
  <main class="mx-auto w-full max-w-6xl space-y-6 p-4 sm:p-8">
    <header class="space-y-2">
      <RouterLink :to="{ name: 'dashboard', params: { tab: 'tools' } }" class="inline-flex min-h-11 items-center text-sm text-muted-foreground hover:text-foreground">
        {{ $t('dashboard.tabTools') }}
      </RouterLink>
      <h1 class="text-2xl font-bold sm:text-3xl">{{ $t('tools.readableFormats.title') }}</h1>
      <p class="text-muted-foreground">{{ $t('tools.readableFormats.dsNote') }}</p>
    </header>

    <p v-if="failed" role="status">{{ $t('tools.readableFormats.failed') }}</p>
    <p v-else-if="!platforms" role="status">{{ $t('common.loading') }}</p>
    <div v-else class="grid items-start gap-4 md:grid-cols-2">
      <section v-for="platform in platforms" :key="platform.tag" class="space-y-3 rounded-xl border border-border bg-card p-4 sm:p-5">
        <h2 class="text-lg font-semibold">{{ platform.name }}</h2>
        <ul class="flex flex-wrap gap-2" :aria-label="$t('tools.readableFormats.extensions')">
          <li v-for="extension in platform.extensions" :key="extension" class="rounded-md bg-muted px-2 py-1 font-mono text-sm">.{{ extension }}</li>
        </ul>
        <p v-if="platform.cartridgeZip" class="text-sm text-muted-foreground">{{ $t('tools.readableFormats.zip') }}</p>
        <p v-if="!platform.bios.length" class="text-sm text-muted-foreground">{{ $t('tools.readableFormats.noBios') }}</p>
        <div v-for="bios in platform.bios" :key="bios.condition" class="space-y-1 border-t border-border pt-3 text-sm">
          <h3 class="font-semibold">{{ $t('tools.readableFormats.' + bios.condition) }}</h3>
          <p v-if="bios.present.length">
            {{ $t('tools.readableFormats.present') }}
            <code class="break-all">{{ bios.present.join(', ') }}</code>
          </p>
          <p v-else>
            {{ $t('tools.readableFormats.missing', { files: bios.anyOf.join(' / '), folder: bios.folder }) }}
          </p>
        </div>
      </section>
    </div>
  </main>
</template>
