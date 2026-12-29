import type { Picture } from '@/api/pictures'
import { i18n } from '@/i18n'

/** Where a picture comes from, in words. What the console does not say is unknown, never guessed. */
export function sourceText(source: string | null): string {
  const { t, te } = i18n.global
  const key = `pictures.source.${source}`
  return source && te(key, 'en') ? t(key) : t('pictures.unknown')
}

export function regionText({ region }: Pick<Picture, 'region'>): string {
  const { t, te } = i18n.global
  const keys = (region ?? '').split(',').map((code) => `pictures.regions.${code}`)
  return keys.every((key) => te(key, 'en')) ? keys.map((key) => t(key)).join(', ') : t('pictures.unknown')
}
