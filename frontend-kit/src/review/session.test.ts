// Review mode (spike): the page's own language loader, given the catalog and the language list of a review session, reads the drafts with their marks, in a tab that is
// otherwise `required` (the server serves English alone). The loader reads the global `fetch` at each call, so the session's answers are used.
import { afterEach, describe, expect, it } from 'vitest'
import { get } from 'svelte/store'
import { createL10n } from '../l10n/createL10n'
import { parse } from './markers'
import { reviewCatalog, reviewLanguages } from './start'
import type { Word } from './sheet'

const real = globalThis.fetch
afterEach(() => {
  globalThis.fetch = real
})

const words: Word[] = [
  { id: 'doc_book', kind: 'web', english: 'Book', draft: 'Livre' },
  { id: 'doc_count', kind: 'web', english: '{n, plural, one {# book} other {# books}}', draft: '{n, plural, one {# livre} other {# livres}}' }
]

describe('a review session through the page\'s own loader', () => {
  it('reads the drafts, marked, though the server offers English alone; a loader made before the session still uses the session\'s answers', async () => {
    const storage = new Map<string, string>()
    const l10n = createL10n({
      english: { doc_book: 'Book', doc_count: '{n, plural, one {# book} other {# books}}' },
      apiBase: 'http://api',
      storage: { getItem: (k) => storage.get(k) ?? null, setItem: (k, v) => void storage.set(k, v) } as Storage,
      document: null,
      navigatorLanguages: []
    })
    const asked: string[] = []
    const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 })
    // the session installs its fetch AFTER the loader was made
    globalThis.fetch = (async (input: RequestInfo | URL) => {
      const url = String(input)
      asked.push(url)
      if (url.endsWith('/l10n/web/languages')) return json(reviewLanguages({ approval: 'required', languages: [{ code: 'en', name: 'English' }] }, 'fr'))
      if (url.endsWith('/l10n/web/catalog/fr')) return json(reviewCatalog({ messages: {} }, 'fr', words))
      return new Response('', { status: 404 })
    }) as typeof fetch
    storage.set('doc.interface_language', 'fr')
    await l10n.init()
    expect(get(l10n.language)).toBe('fr')
    const t = get(l10n.t)
    expect(parse(t('doc_book'))).toEqual({ plain: 'Livre', spans: [{ index: 0, start: 0, end: 5 }] })
    expect(parse(t('doc_count', { n: 3 })).plain).toBe('3 livres')
    expect(asked.every((u) => u.startsWith('http://api/l10n/web/'))).toBe(true)
  })
})
