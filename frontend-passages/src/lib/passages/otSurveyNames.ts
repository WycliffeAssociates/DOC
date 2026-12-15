// The book names in the four "Add OT Survey" labels (`passages_add_ot_rg1` to `passages_add_ot_rg4`, docs/L10N.md, "Book names are never machine-drafted").
// The messages carry `{from}` and `{to}`; the names are not drafted: they are the names the page's language has in the platform's book list (the route the
// Passages page already reads for its books, which takes the language's own name and kitchen's before the English one), and the English name where the
// language has none. The language is the first CHOSEN language (step 1), not the interface language. There is no second name source here: the English table is the one the page already has (`bible-books.ts`).
import { booksMap } from '../bible-books'

export type BookNames = ReadonlyArray<readonly [string, string]>

/** The first and the last book of each range, as the buttons define them. */
export const OT_SURVEY_RANGES = {
  rg1: { from: 'gen', to: 'deu' },
  rg2: { from: 'jos', to: 'est' },
  rg3: { from: 'job', to: 'sng' },
  rg4: { from: 'isa', to: 'mal' }
} as const

export type OtSurveyGroup = keyof typeof OT_SURVEY_RANGES
export type RangeNames = { from: string; to: string }

const FSI = '⁨'
const PDI = '⁩'

/** English or a regional English (`en-GB`): the names are the English table's and need no direction isolate. */
export function isEnglish(language: string): boolean {
  const l = language.toLowerCase()
  return l === '' || l === 'en' || l.startsWith('en-') || l.startsWith('en_')
}

/** The name of a book in the list the language has (a non-empty name), else the English name, else the code. */
export function bookName(code: string, names: BookNames): string {
  const own = names.find(([c]) => c === code)?.[1]?.trim()
  return own ? own : (booksMap[code] ?? code)
}

/**
 * The `{from}` and `{to}` of the four labels. `names` is the book list of `namesLanguage` (the first chosen language; empty for English or a language with no list),
 * `sentenceLanguage` is the interface language of the words around the names. A name sits in a direction isolate unless the sentence is English and the name is the English one, so that a right-to-left name
 * inside a left-to-right sentence (a Persian name in an English label, or the English fallback inside an Arabic one) keeps its own order and does not reorder the brackets.
 */
export function otSurveyRangeNames(
  names: BookNames,
  sentenceLanguage: string,
  namesLanguage: string = sentenceLanguage
): Record<OtSurveyGroup, RangeNames> {
  // an English sentence around an English name needs no isolate (the plain text of before); any other name, or any name in a sentence that is not English, gets one
  const wrap = (s: string, code: string): string =>
    isEnglish(sentenceLanguage) && s === (booksMap[code] ?? code) ? s : `${FSI}${s}${PDI}`
  const one = (group: OtSurveyGroup): RangeNames => ({
    from: wrap(bookName(OT_SURVEY_RANGES[group].from, names), OT_SURVEY_RANGES[group].from),
    to: wrap(bookName(OT_SURVEY_RANGES[group].to, names), OT_SURVEY_RANGES[group].to)
  })
  return { rg1: one('rg1'), rg2: one('rg2'), rg3: one('rg3'), rg4: one('rg4') }
}
