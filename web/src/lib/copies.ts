import type { GameCopy } from '@/api/client'
import { i18n } from '@/i18n'
import type en from '@/i18n/en/copies'
import { fileExt, formatDate, formatSize } from '@/lib/format'
import { RESUME_STAMP, stampLabel } from '@/lib/states'

const ORIGINS = ['web', 'load', 'restore', 'console', 'sync'] satisfies (keyof typeof en.origin)[]

export const copyDate = (copy: GameCopy) => formatDate(copy.time * 1000)

/** What the copy is of, why it was kept and its size. Its extension only when `several` files have copies: the rest of the name is the game's. */
export function copyDetails(copy: GameCopy, several: boolean): string {
  const { t } = i18n.global
  const state = copy.stamp === RESUME_STAMP ? t('game.resumeState') : stampLabel(copy.stamp ?? '')
  const of = copy.kind === 'state' ? [copy.core, state] : [several ? `.${fileExt(copy.file)}` : '']
  // The console may name one the page does not know yet.
  const origin = ORIGINS.find((o) => o === copy.origin) ?? 'other'
  return [...of, t(`copies.origin.${origin}`), formatSize(copy.size)].filter(Boolean).join(' · ')
}
