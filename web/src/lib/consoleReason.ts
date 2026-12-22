import { i18n } from '@/i18n'
import en from '@/i18n/en/reason'

/** The console only says that it failed, which the page says already. */
export const BARE = ['delete failed', 'move failed', 'mkdir failed']

/** Which reason the console gave, and the name it quoted, or null for words the page does not know. */
export function reasonKey(said: string): { key: string; name: string } | null {
  // Some start with the name of the file, between quotes.
  const quoted = /^"(.*)" (?=ends |has |starts )/.exec(said)
  const words = quoted ? `"{name}" ${said.slice(quoted[0].length)}` : said
  const known = Object.entries(en).find(([, text]) => text === words)
  return known ? { key: known[0], name: quoted?.[1] ?? '' } : null
}

/**
 * Why the console refused, in the language of the page: it answers in English, in fixed words.
 * Empty when it gave no reason.
 */
export function consoleReason(said: string): string {
  if (BARE.includes(said)) return ''
  const known = reasonKey(said)
  return known ? i18n.global.t(`reason.${known.key}`, { name: known.name }) : said
}
