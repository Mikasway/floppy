import type { Router } from 'vue-router'
import type { GameRef } from '@/api/client'
import { platformRoute } from '@/api/platforms'
import { i18n } from '@/i18n'
import { toast } from '@/lib/toast'

/** Another game took the place of the one shown: back to the list, and why. Nothing is asked again. */
export function leaveStaleGame(router: Router) {
  return (game: GameRef) => {
    const { name, params, query } = router.currentRoute.value
    const shown = (name === 'game' || name === 'guide-view') && params.tag === game.tag && Number(params.id) === game.id
    if (!shown) return
    router.push(platformRoute(game.tag, query.page ? { page: query.page } : {}))
    toast(i18n.global.t('game.staleList'))
  }
}
