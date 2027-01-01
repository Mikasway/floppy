import { i18n } from '@/i18n'
import type en from '@/i18n/en/reason'

/** The words of the console for each reason the page can tell. `"{name}"` stands for a name it quotes. */
export const SAID: Record<keyof typeof en, string> = {
  noGame: 'game not found',
  invalidCollectionName: 'invalid collection name',
  invalidCollectionCover: 'invalid PNG cover',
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
  nameTaken: '{} already exists',
  full: 'not enough space on the card',
  tooBig: 'the card cannot store a file this big',
  running: 'the game is running',
  copyGone: 'copy not found',
  copyNoRoom: 'not enough space on the card to keep a copy of the file it replaces',
  copyTooBig: 'the file on the card is too big to be copied first, nothing was replaced',
  copyFailed: 'the file on the card could not be copied first, nothing was replaced',
  otherName: 'the card lists that file under another name',
  hiddenNotKept: 'the hidden games could not be kept, nothing was moved',
  hiddenShows: 'a hidden game would show there, nothing was moved',
  hiddenNoSave: 'a file named like a hidden game cannot become a save, nothing was moved',
  hasPatches: 'this game has patches, it was not renamed',
  stateProtected: 'the state is protected',
}

/** A game the card would not rename: the words of its system, which has a number for a card it cannot write to. */
const READ_ONLY = /^rename failed: .*\(os error 30\)$/

/** Which reason the console gave, and the name it quoted, or null for words the page does not know. */
export function reasonKey(said: string): { key: string; name: string } | null {
  // Some start with the name of the file, between quotes.
  const quoted = /^"(.*)" (?=ends |has |starts )/.exec(said)
  const words = quoted ? `"{name}" ${said.slice(quoted[0].length)}` : said
  const known = Object.entries(SAID).find(([, text]) => text === words)
  if (known) return { key: known[0], name: quoted?.[1] ?? '' }
  // The one that names a file without quotes.
  const taken = /^(.+) already exists$/.exec(said)
  if (taken) return { key: 'nameTaken', name: taken[1]! }
  return READ_ONLY.test(said) ? { key: 'readOnly', name: '' } : null
}

/**
 * Why the console refused, in the language of the page: it answers in English, in fixed words.
 * Empty for words the page does not know: it then only says what failed, never half in English.
 */
export function consoleReason(said: string): string {
  const known = reasonKey(said)
  return known ? i18n.global.t(`reason.${known.key}`, { name: known.name }) : ''
}
