import { i18n } from '@/i18n'
import en from '@/i18n/en/reason'

/** Why the console refused, in the language of the page. It answers in English, in fixed words. */
export function consoleReason(said: string): string {
  // Some start with the name of the file, between quotes.
  const quoted = /^"(.*)" (?=ends |has |starts )/.exec(said)
  const words = quoted ? `{name} ${said.slice(quoted[0].length)}` : said
  const known = Object.entries(en).find(([, text]) => text === words)
  return known ? i18n.global.t(`reason.${known[0]}`, { name: quoted ? `"${quoted[1]}"` : '' }) : said
}
