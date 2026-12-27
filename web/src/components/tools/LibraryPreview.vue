<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { aboutsIn, picturesIn, type Gift, type Kept, type Plan } from '@/lib/library/plan'
import LibraryPicture from '@/components/tools/LibraryPicture.vue'
import Button from '@/components/ui/Button.vue'
import Modal from '@/components/ui/Modal.vue'
import { ChevronDown } from 'lucide-vue-next'

/** What a library would bring, before anything is sent, and what the user takes of it. */
const props = defineProps<{ plan: Plan }>()
const emit = defineEmits<{ send: [gifts: Gift[]]; close: [] }>()
const { t } = useI18n()

/** The systems the user leaves out, and the games of another name they say are the same. */
const without = reactive(new Set<string>())
const same = reactive(new Set<Gift>())
const opened = reactive(new Set<string>())
const showKept = ref(false)

function toggle<T>(set: Set<T>, one: T) {
  if (!set.delete(one)) set.add(one)
}

const chosen = computed(() => [
  ...props.plan.shelves.filter(({ tag }) => !without.has(tag)).flatMap(({ gifts }) => gifts),
  ...props.plan.twins.filter((gift) => same.has(gift)),
])
const nothing = computed(() => !props.plan.shelves.length && !props.plan.twins.length)
const strangers = computed(() => props.plan.absent === props.plan.games)
const keptText = computed(() => {
  const pictures = props.plan.kept.filter(({ picture }) => picture === 'kept').length
  const abouts = props.plan.kept.filter(({ about }) => about === 'kept').length
  if (!pictures) return t('tools.library.hadAbouts', abouts)
  if (!abouts) return t('tools.library.hadPictures', pictures)
  return t('tools.library.hadBoth', { pictures: t('tools.library.pictures', pictures), abouts: t('tools.library.abouts', abouts) })
})

const brings = (gifts: Gift[]) => t('tools.library.brings', {
  pictures: t('tools.library.pictures', picturesIn(gifts)), abouts: t('tools.library.abouts', aboutsIn(gifts)),
})
const giftText = ({ picture, about }: Gift) => t(`tools.library.gift.${picture ? (about ? 'both' : 'picture') : 'about'}`)
function keptGame({ picture, about }: Kept): string {
  if (picture === 'kept' && about === 'kept') return t('tools.library.kept.both')
  if (picture === 'kept') return t(`tools.library.kept.${about === 'added' ? 'pictureAdded' : 'picture'}`)
  return t(`tools.library.kept.${picture === 'added' ? 'aboutAdded' : 'about'}`)
}
</script>

<template>
  <!-- Dark for the browser too: it would fill a box that is not checked in white. -->
  <Modal :title="$t(nothing ? 'tools.library.nothingTitle' : 'tools.library.previewTitle')" class="scheme-dark" @close="emit('close')">
    <p v-if="nothing" class="text-sm text-foreground/80">
      {{ strangers ? $t('tools.library.noGame', plan.games) : $t('tools.library.nothingBody') }}
    </p>
    <template v-else>
      <dl class="grid shrink-0 gap-2 text-sm">
        <div class="flex justify-between gap-4">
          <dt class="text-muted-foreground">{{ $t('tools.library.picturesAdded') }}</dt>
          <dd class="font-medium tabular-nums">{{ picturesIn(chosen) }}</dd>
        </div>
        <div class="flex justify-between gap-4">
          <dt class="text-muted-foreground">{{ $t('tools.library.aboutsAdded') }}</dt>
          <dd class="font-medium tabular-nums">{{ aboutsIn(chosen) }}</dd>
        </div>
      </dl>

      <section v-if="plan.shelves.length" class="grid shrink-0 gap-2 text-sm">
        <h3 class="font-semibold">{{ $t('tools.library.byConsole') }}</h3>
        <ul class="divide-y divide-border rounded-lg border border-border bg-surface-sunken">
          <li v-for="{ tag, name, gifts } in plan.shelves" :key="tag">
            <div class="flex items-center gap-2 py-1 pr-1 pl-3">
              <label class="flex min-w-0 flex-1 cursor-pointer items-start gap-3 py-1.5">
                <input type="checkbox" :checked="!without.has(tag)" class="mt-0.5 h-4 w-4 shrink-0 accent-primary" @change="toggle(without, tag)" />
                <span class="min-w-0">
                  <span class="block break-words font-medium">{{ name }}</span>
                  <span class="text-muted-foreground">{{ brings(gifts) }}</span>
                </span>
              </label>
              <button
                type="button"
                class="grid h-9 w-9 shrink-0 cursor-pointer place-items-center rounded-lg text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                :aria-expanded="opened.has(tag)"
                :aria-label="$t('tools.library.seeGames', { name })"
                :title="$t('tools.library.seeGames', { name })"
                @click="toggle(opened, tag)"
              >
                <ChevronDown class="h-4 w-4" :class="opened.has(tag) && 'rotate-180'" />
              </button>
            </div>
            <ul v-if="opened.has(tag)" class="px-3 pb-1">
              <li v-for="gift in gifts" :key="gift.game.rom" class="flex items-center gap-3 border-t border-border py-2">
                <LibraryPicture :file="gift.picture" />
                <span class="min-w-0">
                  <span class="block break-words font-medium">{{ gift.game.name }}</span>
                  <span class="text-muted-foreground">{{ giftText(gift) }}</span>
                </span>
              </li>
            </ul>
          </li>
        </ul>
      </section>

      <section v-if="plan.twins.length" class="grid shrink-0 gap-2 text-sm">
        <div class="space-y-1">
          <h3 class="font-semibold">{{ $t('tools.library.twinsTitle') }}</h3>
          <p class="text-muted-foreground">{{ $t('tools.library.twinsNote') }}</p>
        </div>
        <ul class="divide-y divide-border rounded-lg border border-border bg-surface-sunken">
          <li v-for="gift in plan.twins" :key="`${gift.game.tag}/${gift.game.rom}`">
            <label class="flex cursor-pointer items-center gap-3 px-3 py-2">
              <input type="checkbox" :checked="same.has(gift)" class="h-4 w-4 shrink-0 accent-primary" @change="toggle(same, gift)" />
              <LibraryPicture :file="gift.picture" />
              <span class="min-w-0 grow break-words">
                <span class="block font-medium">{{ gift.game.name }}</span>
                <span class="text-muted-foreground">{{ $t('tools.library.inFolder', { name: gift.from }) }}</span>
              </span>
              <span class="shrink-0 self-start text-muted-foreground">{{ gift.game.tag }}</span>
            </label>
          </li>
        </ul>
      </section>

      <section v-if="plan.kept.length || plan.absent" class="grid shrink-0 gap-2 text-sm">
        <h3 class="font-semibold">{{ $t('tools.library.keptTitle') }}</h3>
        <template v-if="plan.kept.length">
          <p class="text-muted-foreground">{{ keptText }}</p>
          <ul v-if="showKept" class="divide-y divide-border rounded-lg border border-border bg-surface-sunken px-3">
            <li v-for="one in plan.kept" :key="`${one.game.tag}/${one.game.rom}`" class="flex justify-between gap-4 py-2">
              <span class="min-w-0 break-words">
                <span class="block font-medium">{{ one.game.name }}</span>
                <span class="text-muted-foreground">{{ keptGame(one) }}</span>
              </span>
              <span class="shrink-0 text-muted-foreground">{{ one.game.tag }}</span>
            </li>
          </ul>
          <button
            v-else
            type="button"
            class="cursor-pointer justify-self-start rounded-sm underline underline-offset-[3px] hover:text-accent-light focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            @click="showKept = true"
          >
            {{ $t('tools.library.seeKept', plan.kept.length) }}
          </button>
        </template>
        <p v-if="plan.absent" class="text-muted-foreground">{{ $t('tools.library.absent', plan.absent) }}</p>
      </section>
    </template>
    <p v-if="plan.leftPictures" class="shrink-0 text-sm text-muted-foreground">{{ $t('tools.library.leftPictures', plan.leftPictures) }}</p>
    <p v-if="plan.leftLists" class="shrink-0 text-sm text-muted-foreground">{{ $t('tools.library.leftLists', plan.leftLists) }}</p>

    <template #footer>
      <Button v-if="nothing" @click="emit('close')">{{ $t('common.close') }}</Button>
      <template v-else>
        <Button variant="ghost" @click="emit('close')">{{ $t('common.cancel') }}</Button>
        <Button :disabled="!chosen.length" @click="emit('send', chosen)">{{ $t('tools.library.confirm') }}</Button>
      </template>
    </template>
  </Modal>
</template>
