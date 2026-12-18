// Review mode, started: loaded only for a review address on an allowed site (`ask.ts`). It makes the page's language machinery read the drafts of one language,
// in this tab only, by answering the page's two catalog calls itself:
//   GET {api}/l10n/web/languages         the server's list, plus the language under review when the server (under `required`) does not offer it
//   GET {api}/l10n/web/catalog/{lang}    the server's approved words, plus every drafted word of the language, each carrying a mark (`markers.ts`)
// The two calls are answered from the platform's own routes (the approved words from the ordinary route, the drafts from `/l10n/review/words/{lang}`); every other call goes
// to the network untouched. No answer, name or address of a reviewer is sent anywhere: the only calls are those reads from the platform's own API.
import { mark } from './markers'
import { Marking } from './dom'
import { forgetReviewSession } from './ask'
import { currentAnswer, hintSeen, markHintSeen, tabAnswers } from './sheet'
import type { Word } from './sheet'
import { mountReview } from './ui'

type Served = { requested?: string; language?: string; approval?: string; version?: string; messages?: Record<string, string>; step?: string }
type Lang = { code: string; name: string; english_name?: string }
type Listed = { approval?: string; languages?: Lang[] }
type WordList = { language: string; words: Word[] }

const STORED_LANGUAGE = 'doc.interface_language' // the key of the page's own language choice (l10n/messages.ts STORAGE_KEY)

function urlOf(input: RequestInfo | URL): string {
  return typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
}

function json(body: unknown): Response {
  return new Response(JSON.stringify(body), { status: 200, headers: { 'content-type': 'application/json', 'cache-control': 'no-store' } })
}

/** The catalog the page reads in a review session: what the server serves, with every drafted word of the language added, marked with its place in the review list. */
export function reviewCatalog(served: Served | null, lang: string, words: readonly Word[]): Served {
  const messages: Record<string, string> = { ...(served?.messages ?? {}) }
  words.forEach((w, i) => {
    if (w.kind === 'web') messages[w.id] = mark(i, w.draft)
  })
  return { requested: lang, language: lang, approval: 'review', version: 'review', messages }
}

/** The language list of a review session: the server's, with the language under review added (named by its code) when the server does not offer it. */
export function reviewLanguages(list: Listed | null, lang: string): { approval: string; languages: Lang[] } {
  const languages = list?.languages?.length ? [...list.languages] : [{ code: 'en', name: 'English' }]
  if (!languages.some((l) => l.code.toLowerCase() === lang.toLowerCase())) languages.push({ code: lang, name: lang })
  return { approval: 'review', languages }
}

export async function startReview(apiBase: string, lang: string): Promise<void> {
  const base = apiBase.replace(/\/+$/, '')
  const real = fetch.bind(globalThis)
  const listed = await real(`${base}/l10n/review/words/${encodeURIComponent(lang)}`)
  if (!listed.ok) return
  const list = (await listed.json()) as WordList
  // the order of the words is the order of the list: the index in a mark is the index here
  const words = list.words
  const catalogUrl = `${base}/l10n/web/catalog/${encodeURIComponent(lang)}`
  const languagesUrl = `${base}/l10n/web/languages`
  globalThis.fetch = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const url = urlOf(input)
    if (url === languagesUrl) {
      const r = await real(input, init)
      return json(reviewLanguages(r.ok ? ((await r.json()) as Listed) : null, lang))
    }
    if (url === catalogUrl || url.startsWith(`${catalogUrl}?`)) {
      const r = await real(input, init)
      return json(reviewCatalog(r.ok ? ((await r.json()) as Served) : null, lang, words))
    }
    return real(input, init)
  }
  // the page's language is the one under review for this tab; the reader's own stored choice comes back when they leave
  let before: string | null = null
  try {
    before = localStorage.getItem(STORED_LANGUAGE)
    localStorage.setItem(STORED_LANGUAGE, lang)
  } catch {
    /* storage is blocked: the page's own default applies */
  }

  // this tab's view of the answers; the tabs of the address share one storage and do not write over each other (`tabAnswers`)
  const answers = tabAnswers(safeLocal, lang)
  const status = (i: number) => {
    const w = words[i]
    const a = w ? currentAnswer(w, answers.get()) : undefined // an answer given for another text of the word leaves it to do
    return a === undefined ? 'todo' : a.choice === 'skip' ? 'skip' : 'done'
  }
  let ui: { refresh: () => void } | null = null
  const marking = new Marking(document, status, () => ui?.refresh())
  ui = mountReview({
    document,
    lang,
    words,
    marking,
    getAnswers: answers.get,
    setAnswer: answers.set,
    // Clear my answers: this language's keys only (other languages, the page's own language choice and the hint's key stay), and the screen's copy
    clearAnswers: answers.clear,
    hintSeen: () => hintSeen(safeLocal()),
    markHintSeen: () => void markHintSeen(safeLocal()),
    leave: () => {
      try {
        if (before === null) localStorage.removeItem(STORED_LANGUAGE)
        else localStorage.setItem(STORED_LANGUAGE, before)
      } catch {
        /* nothing to restore */
      }
      forgetReviewSession()
      const url = new URL(location.href)
      url.searchParams.delete('review')
      location.assign(url.href)
    }
  })
  // another tab of this address answered or cleared: this tab shows what storage holds now. The browser sends `storage` to the other tabs of the address only. A tab that was
  // kept aside (the back and forward cache) or frozen may have missed it, so the tab also looks again when it is shown.
  const again = (key: string | null) => {
    if (answers.storageChanged(key)) ui?.refresh()
  }
  window.addEventListener('storage', (e) => again(e.key))
  window.addEventListener('pageshow', (e) => {
    if (e.persisted) again(null)
  })
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') again(null)
  })
  const begin = () => {
    marking.start()
    ui?.refresh()
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', begin, { once: true })
  else begin()
}

function safeLocal(): Storage | null {
  try {
    return localStorage
  } catch {
    return null
  }
}
