// What the resource types page (wizard step 3) asks for and what it shows while it waits. Each chosen language is asked for its own offers, for the books chosen in step 2. A language
// can answer with nothing (it has no text for any of those books: the book is listed in step 2 because the other language has it), with an error, or not at all. None of these may keep
// the page on "loading": the page waits only for a language whose answer is still to come, shows the offers of the languages that have some, and says so when no language has any.
// Nothing here imports Svelte, a store or the environment, so a unit test can read it.

/** What one language's request is at: still asked, answered (the list may be empty), or not answered (an error, or no reply in time). */
export type LanguageOffers =
  | { status: 'loading' }
  | { status: 'ready'; offers: Array<[string, string, string]> }
  | { status: 'failed' }

/** What the page shows: the wait message, the offers, or the message that no language offers anything. */
export type OffersView = 'loading' | 'offers' | 'none'

/** The longest the page waits for one language's answer. The server may clone the language's repositories first, so it is long; but it ends. */
export const OFFERS_TIMEOUT_MS = 5 * 60 * 1000

/** `<api><shared>/<lang>/<books>?for_books=true` (`sharedResourceTypesUrl` has its trailing slash, as the environment keeps it). */
export function resourceTypesUrl(apiRootUrl: string, sharedResourceTypesUrl: string, langCode: string, bookCodes: string[]): string {
  return `${apiRootUrl}${sharedResourceTypesUrl}${langCode}/${bookCodes.join(',')}?for_books=true`
}

/** A reply that is not a list of `[code, name]` pairs is an error, not an empty answer. */
function asOffers(langCode: string, body: unknown): Array<[string, string, string]> {
  if (!Array.isArray(body)) throw new Error('the resource types answer is not a list')
  return body.map((entry) => {
    if (!Array.isArray(entry) || typeof entry[0] !== 'string' || typeof entry[1] !== 'string') {
      throw new Error('a resource type is not a [code, name] pair')
    }
    return [langCode, entry[0], entry[1]]
  })
}

/**
 * Ask for one language's offers. It always ends: with the offers (an empty list is an answer), or with `failed` for an error status, an unreadable body, a network error, or no reply within
 * `timeoutMs` (the request is then aborted).
 */
export async function loadLanguageOffers(
  fetcher: typeof fetch,
  url: string,
  langCode: string,
  timeoutMs: number = OFFERS_TIMEOUT_MS
): Promise<LanguageOffers> {
  const controller = new AbortController()
  let timer: ReturnType<typeof setTimeout> | undefined
  const timedOut = new Promise<LanguageOffers>((resolve) => {
    timer = setTimeout(() => {
      controller.abort()
      resolve({ status: 'failed' })
    }, timeoutMs)
  })
  const answered = (async (): Promise<LanguageOffers> => {
    try {
      const response = await fetcher(url, { signal: controller.signal })
      if (!response.ok) return { status: 'failed' }
      return { status: 'ready', offers: asOffers(langCode, await response.json()) }
    } catch {
      return { status: 'failed' }
    }
  })()
  try {
    return await Promise.race([answered, timedOut])
  } finally {
    clearTimeout(timer)
  }
}

/** Loading while any language is still to answer; otherwise the offers if any language has one; otherwise `none`. */
export function offersView(languages: LanguageOffers[]): OffersView {
  if (languages.some((l) => l.status === 'loading')) return 'loading'
  return languages.some((l) => l.status === 'ready' && l.offers.length > 0) ? 'offers' : 'none'
}
