// The one file of review mode that every visitor's page carries (a few lines): it looks at the address and, only when the address asks for review (`?review=fr`), asks the
// platform's API whether review mode is on for this site, and only when the API says yes loads the review module (`start.ts`, its own chunk). On a site where review mode is
// not allowed the API answers 404, nothing more is loaded, nothing changes, and no draft is asked for.

export type ReviewStart = { startReview: (apiBase: string, lang: string) => Promise<void> }

export type AskDeps = {
  search?: string
  session?: Pick<Storage, 'getItem' | 'setItem'> | null
  doFetch?: typeof fetch
  load?: () => Promise<ReviewStart>
}

const SESSION_KEY = 'doc.review.session'
const TAG = /^[A-Za-z0-9-]{1,35}$/

/** The language the address asks to review (`?review=fr`), else the one this tab is already reviewing; `null` when neither. */
export function reviewLanguage(search: string, remembered: string | null): string | null {
  const asked = new URLSearchParams(search).get('review')
  const lang = asked ?? remembered
  return lang !== null && TAG.test(lang) ? lang : null
}

function browserSession(): Pick<Storage, 'getItem' | 'setItem'> | null {
  try {
    return typeof sessionStorage === 'undefined' ? null : sessionStorage
  } catch {
    return null
  }
}

/** Called before the page's own language starts (`initL10n`). Never throws; a visitor with no review address passes through with no request. */
export async function askForReview(apiBase: string, deps: AskDeps = {}): Promise<void> {
  try {
    const search = deps.search ?? (typeof location === 'undefined' ? '' : location.search)
    const session = deps.session !== undefined ? deps.session : browserSession()
    let remembered: string | null = null
    try {
      remembered = session?.getItem(SESSION_KEY) ?? null
    } catch {
      remembered = null
    }
    const lang = reviewLanguage(search, remembered)
    if (lang === null) return
    const doFetch = deps.doFetch ?? (typeof fetch === 'function' ? fetch.bind(globalThis) : undefined)
    if (!doFetch) return
    const status = await doFetch(`${apiBase.replace(/\/+$/, '')}/l10n/review/status`)
    if (!status.ok) return
    try {
      session?.setItem(SESSION_KEY, lang)
    } catch {
      /* the session lasts until the address changes */
    }
    const load = deps.load ?? (() => import('./start'))
    const module = await load()
    await module.startReview(apiBase, lang)
  } catch {
    /* review mode is not available: the page goes on as it always does */
  }
}

/** Leave review mode in this tab (the address no longer asks, and the tab forgets it). */
export function forgetReviewSession(session: Pick<Storage, 'setItem'> | null = browserSession()): void {
  try {
    session?.setItem(SESSION_KEY, '')
  } catch {
    /* nothing to forget */
  }
}
