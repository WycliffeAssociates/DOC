// Review mode (spike), the gate on the page's side: nothing is asked, loaded or stored unless the address asks for review AND the platform says review mode is on for this site.
import { describe, expect, it } from 'vitest'
import { askForReview, reviewLanguage } from './ask'
import type { ReviewStart } from './ask'

function memory(initial: Record<string, string> = {}) {
  const data = { ...initial }
  return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => void (data[k] = v) }
}

function setup(status: number | 'throws') {
  const calls: string[] = []
  const started: [string, string][] = []
  const doFetch = (async (input: RequestInfo | URL) => {
    calls.push(String(input))
    if (status === 'throws') throw new Error('offline')
    return new Response('{}', { status })
  }) as typeof fetch
  let loaded = 0
  const load = async (): Promise<ReviewStart> => {
    loaded++
    return { startReview: async (api, lang) => void started.push([api, lang]) }
  }
  return { calls, started, doFetch, load, loaded: () => loaded }
}

describe('which language an address asks for', () => {
  it('reads ?review=, else the tab\'s remembered session, and only a plausible language tag', () => {
    expect(reviewLanguage('?review=fr', null)).toBe('fr')
    expect(reviewLanguage('?x=1&review=es-419', null)).toBe('es-419')
    expect(reviewLanguage('', 'fr')).toBe('fr')
    expect(reviewLanguage('', null)).toBeNull()
    expect(reviewLanguage('?review=', 'fr')).toBeNull()
    expect(reviewLanguage('?review=../../x', null)).toBeNull()
    expect(reviewLanguage('?review=a%20b', null)).toBeNull()
  })
})

describe('the gate', () => {
  it('an address with no review asks the API nothing and loads nothing', async () => {
    const s = setup(200)
    const session = memory()
    await askForReview('http://api', { search: '?lang=fr', session, doFetch: s.doFetch, load: s.load })
    expect(s.calls).toEqual([])
    expect(s.loaded()).toBe(0)
    expect(session.data).toEqual({})
  })

  it('a site where review mode is not allowed (the API answers 404): one question, no review code loaded, nothing stored', async () => {
    const s = setup(404)
    const session = memory()
    await askForReview('http://api/', { search: '?review=fr', session, doFetch: s.doFetch, load: s.load })
    expect(s.calls).toEqual(['http://api/l10n/review/status'])
    expect(s.loaded()).toBe(0)
    expect(s.started).toEqual([])
    expect(session.data).toEqual({})
  })

  it('an API that cannot be reached is the same as not allowed', async () => {
    const s = setup('throws')
    await askForReview('http://api', { search: '?review=fr', session: memory(), doFetch: s.doFetch, load: s.load })
    expect(s.loaded()).toBe(0)
  })

  it('a site where it is allowed: the module is loaded and started for the language, and the tab remembers it', async () => {
    const s = setup(200)
    const session = memory()
    await askForReview('http://api', { search: '?review=fr', session, doFetch: s.doFetch, load: s.load })
    expect(s.loaded()).toBe(1)
    expect(s.started).toEqual([['http://api', 'fr']])
    expect(session.data['doc.review.session']).toBe('fr')
  })

  it('a tab that is already reviewing goes on after a page change that lost the address', async () => {
    const s = setup(200)
    await askForReview('http://api', { search: '', session: memory({ 'doc.review.session': 'fr' }), doFetch: s.doFetch, load: s.load })
    expect(s.started).toEqual([['http://api', 'fr']])
  })

  it('a remembered session still asks the API: where review is no longer allowed nothing is loaded', async () => {
    const s = setup(404)
    await askForReview('http://api', { search: '', session: memory({ 'doc.review.session': 'fr' }), doFetch: s.doFetch, load: s.load })
    expect(s.loaded()).toBe(0)
  })
})
