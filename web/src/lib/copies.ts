import type { GameCopy } from '@/api/client'
import { i18n } from '@/i18n'
import type en from '@/i18n/en/copies'
import { fileExt, formatDate, formatSize } from '@/lib/format'
import type { ConfirmOptions } from '@/lib/confirm'
import { RESUME_STAMP } from '@/lib/states'

const ORIGINS = ['web', 'load', 'link', 'restore', 'console', 'sync', 'play'] satisfies (keyof typeof en.origin)[]

export const copyDate = (copy: GameCopy) => formatDate(copy.time * 1000)

/** The date of a state, written by the console in its own time. Two may be of the same minute. */
function stateDate(stamp: string): string {
  const [y, m, d, h, min, s] = stamp.split(/[-_]/).map(Number)
  return formatDate(new Date(y!, m! - 1, d, h, min, s).getTime(), true) || stamp
}

/**
 * What tells it from the copies of the game's other files: the end of its name when there are
 * `several`, and always the core of a state, as the game may have states of a core without copies.
 */
function which(copy: GameCopy, several: boolean): string {
  if (copy.kind === 'state') return copy.core ?? ''
  return several ? `.${fileExt(copy.file)}` : ''
}

/** Whether the copies are of more than one file, and each must say which. */
export const severalOf = (copies: GameCopy[]) => new Set(copies.map((c) => fileExt(c.file))).size > 1

/** What is asked before it is given back: which one, and what it takes the place of. */
export function copyQuestion(copy: GameCopy, several: boolean): ConfirmOptions {
  const { t } = i18n.global
  const date = copyDate(copy)
  const file = which(copy, several)
  let body = t('copies.confirmSave')
  if (copy.kind === 'state') {
    body = copy.stamp === RESUME_STAMP
      ? t('copies.confirmResume')
      : t('copies.confirmState', { date: stateDate(copy.stamp ?? '') })
  }
  return {
    title: file ? t('copies.confirmTitleOf', { file, date }) : t('copies.confirmTitle', { date }),
    body,
    confirmLabel: t('copies.confirm'),
  }
}

/** What the copy is of, why it was kept and its size. */
export function copyDetails(copy: GameCopy, several: boolean): string {
  const { t } = i18n.global
  const of = [which(copy, several)]
  if (copy.kind === 'state') {
    of.push(copy.stamp === RESUME_STAMP ? t('game.resumeState') : t('copies.stateOf', { date: stateDate(copy.stamp ?? '') }))
  }
  // The console may name one the page does not know yet.
  const origin = ORIGINS.find((o) => o === copy.origin) ?? 'other'
  return [...of, t(`copies.origin.${origin}`), formatSize(copy.size)].filter(Boolean).join(' · ')
}
