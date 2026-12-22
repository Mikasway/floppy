import { createI18n } from 'vue-i18n'
import en from './en'
import fr from './fr'

type Texts<T> = { [K in keyof T]: T[K] extends string ? string : Texts<T[K]> }

// A text missing in one language does not build.
const messages: Record<'en' | 'fr', Texts<typeof en>> = { en, fr }

/** The browser's first language when the page has it, English otherwise. */
export function pageLanguage(preferred: readonly string[]): keyof typeof messages {
  return /^fr\b/i.test(preferred[0] ?? '') ? 'fr' : 'en'
}

export const i18n = createI18n({
  legacy: false,
  globalInjection: true,
  locale: pageLanguage(navigator.languages ?? [navigator.language]),
  fallbackLocale: 'en',
  messages,
})
