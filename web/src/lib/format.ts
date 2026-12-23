import { i18n } from '@/i18n'

const SIZE_UNITS = ['b', 'kb', 'mb', 'gb', 'tb']

/** Empty for nothing or an unknown size. */
export function formatSize(bytes: number): string {
  if (!bytes || bytes <= 0) return ''
  let v = bytes
  let u = 0
  while (v >= 1024 && u < SIZE_UNITS.length - 1) {
    v /= 1024
    u++
  }
  const { t } = i18n.global
  const n = v.toFixed(v >= 10 || u === 0 ? 0 : 1).replace('.', t('format.decimal'))
  return t(`format.${SIZE_UNITS[u]}`, { n })
}

/** A size that is always written: nothing left is "0 B", not a blank. */
export function formatRoom(bytes: number): string {
  return formatSize(bytes) || i18n.global.t('format.b', { n: 0 })
}

export function formatRelativeTime(ms: number): string {
  if (!ms || ms <= 0) return ''
  const { t } = i18n.global
  const min = Math.floor((Date.now() - ms) / 60000)
  if (min < 1) return t('format.now')
  if (min < 60) return t('format.minutes', { n: min })
  const hr = Math.floor(min / 60)
  if (hr < 24) return t('format.hours', { n: hr })
  return t('format.days', { n: Math.floor(hr / 24) })
}

/** A day and an hour in full, where the user is, to the second when asked. Empty for an unknown date. */
export function formatDate(ms: number, seconds = false): string {
  if (!ms || ms <= 0) return ''
  return new Date(ms).toLocaleString(i18n.global.locale.value, { dateStyle: 'long', timeStyle: seconds ? 'medium' : 'short' })
}

export function stripExtension(name: string): string {
  const i = name.lastIndexOf('.')
  return i > 0 ? name.slice(0, i) : name
}

export function fileExt(name: string): string {
  const i = name.lastIndexOf('.')
  return i >= 0 ? name.slice(i + 1).toLowerCase() : ''
}

const PREVIEWABLE = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'svg', 'avif', 'txt', 'log', 'nfo', 'json', 'csv', 'cfg', 'ini']

export function isPreviewable(name: string): boolean {
  return PREVIEWABLE.includes(fileExt(name))
}
