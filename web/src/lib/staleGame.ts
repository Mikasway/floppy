import type { Router } from 'vue-router'
import type { GameRef } from '@/api/client'
import { platformRoute } from '@/api/platforms'
import { i18n } from '@/i18n'
import { toast } from '@/lib/toast'

let oldName: GameRef | undefined

/**
 * The game the page is renaming: what was asked under its old name is refused from then on, and
 * says nothing of the list. Undefined when the rename is refused, or for a page just opened.
 */
export function renamedFrom(game: GameRef | undefined) {
  oldName = game
}

/** Another game took the place of the one shown: back to the list, and why. Nothing is asked again. */
export function leaveStaleGame(router: Router) {
  return (game: GameRef) => {
    const { name, params, query } = router.currentRoute.value
    if (name === 'game' && game.tag === oldName?.tag && game.rom === oldName.rom) return
    const shown = (name === 'game' || name === 'guide-view') && params.tag === game.tag && Number(params.id) === game.id
    if (!shown) return
    router.push(platformRoute(game.tag, query.page ? { page: query.page } : {}))
    toast(i18n.global.t('game.staleList'))
  }
}
