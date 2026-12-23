import type { GameCopy } from '@/api/client'
import { i18n } from '@/i18n'
import type en from '@/i18n/en/copies'
import { fileExt, formatDate, formatSize } from '@/lib/format'
import type { ConfirmOptions } from '@/lib/confirm'
import { RESUME_STAMP } from '@/lib/states'

const ORIGINS = ['web', 'load', 'restore', 'console', 'sync'] satisfies (keyof typeof en.origin)[]

export const copyDate = (copy: GameCopy) => formatDate(copy.time * 1000)

/** The date of a state, written by the console in its own time. */
function stateDate(stamp: string): string {
  const [y, m, d, h, min] = stamp.split(/[-_]/).map(Number)
  return formatDate(new Date(y!, m! - 1, d, h, min).getTime()) || stamp
}

/** What tells it from the copies of the game's other files: the end of its name, or its core. */
const which = (copy: GameCopy) => (copy.kind === 'state' ? copy.core ?? '' : `.${fileExt(copy.file)}`)

/** Whether the copies are of more than one file, or core, and each must say which. */
export const severalOf = (copies: GameCopy[]) => new Set(copies.map(which)).size > 1

/** What is asked before it is given back: which one, and what it takes the place of. */
export function copyQuestion(copy: GameCopy, several: boolean): ConfirmOptions {
  const { t } = i18n.global
  const date = copyDate(copy)
  let body = t('copies.confirmSave')
  if (copy.kind === 'state') {
    body = copy.stamp === RESUME_STAMP
      ? t('copies.confirmResume')
      : t('copies.confirmState', { date: stateDate(copy.stamp ?? '') })
  }
  return {
    title: several ? t('copies.confirmTitleOf', { file: which(copy), date }) : t('copies.confirmTitle', { date }),
    body,
    confirmLabel: t('copies.confirm'),
  }
}

/** What the copy is of, why it was kept and its size. Says which file or core only when there are `several`. */
export function copyDetails(copy: GameCopy, several: boolean): string {
  const { t } = i18n.global
  const of = [several ? which(copy) : '']
  if (copy.kind === 'state') {
    of.push(copy.stamp === RESUME_STAMP ? t('game.resumeState') : t('copies.stateOf', { date: stateDate(copy.stamp ?? '') }))
  }
  // The console may name one the page does not know yet.
  const origin = ORIGINS.find((o) => o === copy.origin) ?? 'other'
  return [...of, t(`copies.origin.${origin}`), formatSize(copy.size)].filter(Boolean).join(' · ')
}
