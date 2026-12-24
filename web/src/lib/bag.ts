import { BagError, type BagChanges, type BagGame, type BagList } from '@/api/bag'
import { PLATFORM_TAGS } from '@/api/platforms'
import { UploadError } from '@/api/upload'
import { i18n } from '@/i18n'
import { formatRoom, formatSize } from '@/lib/format'
import { uploadErrorText } from '@/lib/uploadError'

export type BagStep = 'pack' | 'send' | 'apply'

/** Codes with words of their own, the same whatever was being done. */
const SAID = [
  'not_a_bag', 'newer', 'damaged', 'game_seated', 'save_waiting', 'no_bag', 'other_bag', 'closing', 'card',
] as const

const listOf = (path: string) => /(favorites|finished|recents)\.txt$/.exec(path)?.[1] as BagList | undefined

/** Why a bag was not packed, sent or unpacked, in words. */
export function bagErrorText(e: unknown, step: BagStep): string {
  const { t } = i18n.global
  if (e instanceof UploadError) return uploadErrorText(e, t(`tools.bag.failed.${step}`))
  if (!(e instanceof BagError)) return t(`tools.bag.failed.${step}`)
  const list = listOf(e.path)
  if (SAID.some((code) => code === e.code)) return t(`tools.bag.error.${e.code}`)
  if (e.code === 'lost' || e.code === 'interrupted') return t(`tools.bag.lost.${step}`)
  if (e.code === 'too_big') return t(step === 'pack' ? 'tools.bag.error.too_big_to_pack' : 'tools.bag.error.too_big')
  if (e.code === 'list_too_long' && list) return t(`tools.bag.listTooLong.${list}`)
  if (e.code === 'unread' && e.path) return t('tools.bag.error.unread', { path: e.path })
  if (e.code === 'no_room') {
    return e.need
      ? t('tools.bag.error.no_room', { need: formatSize(e.need), free: formatRoom(e.free) })
      : t('tools.bag.error.full')
  }
  return t(`tools.bag.failed.${step}`)
}

/** What a bag stopped at, among what the page has words for. */
function stopCause(e: BagError): string {
  if (e.code === 'list_too_long' && listOf(e.path)) return e.code
  return ['no_room', 'closing', 'unread', 'too_big'].includes(e.code) ? e.code : 'card'
}

/** Why a bag stopped on its way in, and at which save. */
export function bagStopText(e: BagError): string {
  const { t } = i18n.global
  const at = e.stopped?.at
  const why = stopCause(e)
  if (why === 'list_too_long') return t(`tools.bag.listTooLong.${listOf(e.path)}`)
  if (at) return t(`tools.bag.stoppedAt.${why}`, { name: at.name, platform: at.platform })
  // Of an error of the card, the console may only know that something was not stored.
  return t(`tools.bag.stoppedHere.${why}`, { path: e.path }, e.stopped?.files ?? 0)
}

/** What to do for the same bag to go on. */
export const bagStopNext = (e: BagError) => i18n.global.t(`tools.bag.stoppedNext.${stopCause(e)}`)

/** Whether what was written before, copies too, may not be stored: the card erred, and not at one save. */
export const bagStopDoubt = (e: BagError) => stopCause(e) === 'card' && !e.stopped?.at

/** Whether the page has a place that gives the old save of this game back. */
const givenBackHere = (game: BagGame) => game.restorable && PLATFORM_TAGS.some((tag) => tag === game.platform)

/** Where the replaced saves are to be found again. */
export function oldSavesText(games: BagGame[]): string {
  const { t } = i18n.global
  const here = games.filter(givenBackHere).length
  if (here === games.length) return t('tools.bag.oldHere', games.length)
  return here ? t('tools.bag.oldSome') : t('tools.bag.oldOnCard', games.length)
}

/** What a bag changes, line by line, without the lines where nothing does. */
export function bagCounts(c: BagChanges): { key: string; n: number }[] {
  return [
    { key: 'savesAdded', n: c.saves_new },
    { key: 'savesReplaced', n: c.saves_replaced.length },
    { key: 'favorites', n: c.lists_added.favorites },
    { key: 'finished', n: c.lists_added.finished },
    { key: 'history', n: c.lists_added.recents },
    { key: 'settings', n: c.settings_replaced },
  ].filter(({ n }) => n > 0)
}

/** What of the bag stays out of the card. */
export function bagLeftOut(c: BagChanges & { skipped?: number }): string[] {
  const { t } = i18n.global
  const lines = [
    { key: 'leftOut.favorites', n: c.lists_left.favorites },
    { key: 'leftOut.finished', n: c.lists_left.finished },
    { key: 'leftOut.history', n: c.lists_left.recents },
    { key: 'leftOut.ignored', n: c.ignored },
    { key: 'leftOut.skipped', n: c.skipped ?? 0 },
  ]
  return lines.filter(({ n }) => n > 0).map(({ key, n }) => t(`tools.bag.${key}`, n))
}
