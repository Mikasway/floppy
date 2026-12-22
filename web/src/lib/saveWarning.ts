import { i18n } from '@/i18n'

export function saveWarning(resumeCores: string[] | undefined | null): string | null {
  if (!resumeCores || resumeCores.length === 0) return null
  return i18n.global.t('game.resumeWins')
}
