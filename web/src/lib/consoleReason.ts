import { i18n } from '@/i18n'
import type en from '@/i18n/en/reason'

/** The words of the console for each reason the page can tell. `"{name}"` stands for a name it quotes. */
export const SAID: Record<keyof typeof en, string> = {
  noGame: 'game not found',
  notPng: 'label must be a png',
  readOnly: 'the card is read-only',
  notStored: 'the card could not store the file',
  unavailable: 'card unavailable',
  folderExists: 'a folder with that name exists',
  emptyName: 'empty file name',
  forbidden: 'forbidden',
  endsBadly: '"{name}" ends with a space or dot, which the card cannot store',
  spaceBeforeExtension: '"{name}" has a space before the extension, which the card cannot store',
  badCharacter: '"{name}" has a character the card cannot store',
  startsWithDot: '"{name}" starts with a dot',
  gone: 'not found',
  sourceGone: 'source not found',
  taken: 'destination already exists',
  fileExists: 'a file with that name exists',
  topDelete: "top-level folders can't be deleted",
  topMove: "top-level folders can't be renamed or moved",
  sameFolder: 'moves must stay within the same subdirectory',
  busy: 'busy',
}

/** Which reason the console gave, and the name it quoted, or null for words the page does not know. */
export function reasonKey(said: string): { key: string; name: string } | null {
  // Some start with the name of the file, between quotes.
  const quoted = /^"(.*)" (?=ends |has |starts )/.exec(said)
  const words = quoted ? `"{name}" ${said.slice(quoted[0].length)}` : said
  const known = Object.entries(SAID).find(([, text]) => text === words)
  return known ? { key: known[0], name: quoted?.[1] ?? '' } : null
}

/**
 * Why the console refused, in the language of the page: it answers in English, in fixed words.
 * Empty for words the page does not know: it then only says what failed, never half in English.
 */
export function consoleReason(said: string): string {
  const known = reasonKey(said)
  return known ? i18n.global.t(`reason.${known.key}`, { name: known.name }) : ''
}
