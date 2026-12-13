// The book names in the four "Add OT Survey" labels (`passages_add_ot_rg1` to `passages_add_ot_rg4`, docs/L10N.md, "Book names are never machine-drafted").
// The messages carry `{from}` and `{to}`; the names are not drafted: they are the names the page's language has in the platform's book list (the route the
// Passages page already reads for its books, which takes the language's own name and kitchen's before the English one), and the English name where the
// language has none. There is no second name source here: the English table is the one the page already has (`bible-books.ts`).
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
 * The `{from}` and `{to}` of the four labels for a page language. A name that is not English sits in a direction isolate when the sentence is not English, so that
 * a right-to-left name inside a left-to-right sentence (or the English fallback inside an Arabic one) keeps its own order and does not reorder the brackets.
 */
export function otSurveyRangeNames(names: BookNames, language: string): Record<OtSurveyGroup, RangeNames> {
  const wrap = (s: string): string => (isEnglish(language) ? s : `${FSI}${s}${PDI}`)
  const one = (group: OtSurveyGroup): RangeNames => ({
    from: wrap(bookName(OT_SURVEY_RANGES[group].from, names)),
    to: wrap(bookName(OT_SURVEY_RANGES[group].to, names))
  })
  return { rg1: one('rg1'), rg2: one('rg2'), rg3: one('rg3'), rg4: one('rg4') }
}

/** The book list of a language from the route the page reads (`/book_codes_for_lang_from_usfm_only/<lang>`): `[code, name]` pairs. */
export async function fetchBookNames(
  language: string,
  apiRootUrl: string,
  bookCodesUrl: string,
  fetchFn: typeof fetch = fetch
): Promise<[string, string][]> {
  const response = await fetchFn(`${apiRootUrl}${bookCodesUrl}${encodeURIComponent(language)}`)
  if (!response.ok) {
    throw new Error(response.statusText)
  }
  const json: unknown = await response.json()
  if (!Array.isArray(json)) {
    return []
  }
  const pairs: [string, string][] = []
  for (const entry of json) {
    if (Array.isArray(entry) && typeof entry[0] === 'string' && typeof entry[1] === 'string') {
      pairs.push([entry[0], entry[1]])
    }
  }
  return pairs
}
