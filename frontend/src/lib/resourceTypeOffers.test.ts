// The resource types page (wizard step 3) ends its wait for every shape of answer: offers, an empty list, an error status, a body that is not a list, a network error, and a reply that
// never comes. The case of the hand test: languages gu and en, a book gu has no text for (Lamentations): gu answers `[]`, en answers its offers, and the page shows en's.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  loadLanguageOffers,
  offersView,
  resourceTypesUrl,
  type LanguageOffers
} from './resourceTypeOffers'

const answer = (body: unknown, ok = true): typeof fetch =>
  (async () => ({ ok, status: ok ? 200 : 500, statusText: 'x', json: async () => body })) as unknown as typeof fetch

const ENGLISH: Array<[string, string]> = [
  ['ulb', 'Unlocked Literal Bible'],
  ['tn', 'Translation Notes']
]

describe('resourceTypesUrl', () => {
  it('is the language, the books and the flag', () => {
    expect(resourceTypesUrl('http://api', '/resource_types/', 'gu', ['lam', 'luk'])).toBe(
      'http://api/resource_types/gu/lam,luk?for_books=true'
    )
  })
})

describe('loadLanguageOffers', () => {
  it('reads the offers with the language in front', async () => {
    const state = await loadLanguageOffers(answer(ENGLISH), 'http://x', 'en')
    expect(state).toEqual({
      status: 'ready',
      offers: [
        ['en', 'ulb', 'Unlocked Literal Bible'],
        ['en', 'tn', 'Translation Notes']
      ]
    })
  })

  it('an empty list is an answer, not a wait', async () => {
    expect(await loadLanguageOffers(answer([]), 'http://x', 'gu')).toEqual({ status: 'ready', offers: [] })
  })

  it('an error status, a body that is not a list and a network error end as failed', async () => {
    expect(await loadLanguageOffers(answer([], false), 'http://x', 'gu')).toEqual({ status: 'failed' })
    expect(await loadLanguageOffers(answer({ detail: 'no' }), 'http://x', 'gu')).toEqual({ status: 'failed' })
    expect(await loadLanguageOffers(answer([['ulb']]), 'http://x', 'gu')).toEqual({ status: 'failed' })
    const down = (async () => {
      throw new TypeError('network')
    }) as unknown as typeof fetch
    expect(await loadLanguageOffers(down, 'http://x', 'gu')).toEqual({ status: 'failed' })
  })

  describe('a reply that never comes', () => {
    beforeEach(() => {
      vi.useFakeTimers()
    })
    afterEach(() => {
      vi.useRealTimers()
    })

    it('ends as failed after the time, and aborts the request', async () => {
      let signal: AbortSignal | undefined
      const never = ((_url: string, init?: RequestInit) => {
        signal = init?.signal ?? undefined
        return new Promise(() => {})
      }) as unknown as typeof fetch
      let state: LanguageOffers = { status: 'loading' }
      const pending = loadLanguageOffers(never, 'http://x', 'gu', 1000).then((s) => (state = s))
      await vi.advanceTimersByTimeAsync(999)
      expect(state).toEqual({ status: 'loading' })
      await vi.advanceTimersByTimeAsync(2)
      await pending
      expect(state).toEqual({ status: 'failed' })
      expect(signal?.aborted).toBe(true)
    })
  })
})

describe('offersView', () => {
  const loading: LanguageOffers = { status: 'loading' }
  const none: LanguageOffers = { status: 'ready', offers: [] }
  const failed: LanguageOffers = { status: 'failed' }
  const some: LanguageOffers = { status: 'ready', offers: [['en', 'ulb', 'Unlocked Literal Bible']] }

  it('waits only while a language has still to answer', () => {
    expect(offersView([loading])).toBe('loading')
    expect(offersView([none, loading])).toBe('loading')
    expect(offersView([some, loading])).toBe('loading')
  })

  it('gu and en with a book gu has no text for: the offers of en, not the wait', () => {
    expect(offersView([none, some])).toBe('offers')
    expect(offersView([some, none])).toBe('offers')
    expect(offersView([failed, some])).toBe('offers')
  })

  it('one language with offers: the offers', () => {
    expect(offersView([some])).toBe('offers')
  })

  it('no language with an offer, or a language that failed: the message, not the wait', () => {
    expect(offersView([none])).toBe('none')
    expect(offersView([none, none])).toBe('none')
    expect(offersView([failed])).toBe('none')
    expect(offersView([none, failed])).toBe('none')
    expect(offersView([])).toBe('none')
  })
})
