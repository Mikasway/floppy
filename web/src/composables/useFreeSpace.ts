import { ref } from 'vue'
import { listVolumes } from '@/api/client'

const free = ref<number | null>(null)

/** The room left on the card for uploads, or null while it is not known. */
export function useFreeSpace() {
  async function refresh() {
    try {
      const card = (await listVolumes(true))?.[0]
      free.value = card?.totalBytes ? card.freeBytes : null
    } catch {
      free.value = null
    }
  }
  return { free, refresh }
}
