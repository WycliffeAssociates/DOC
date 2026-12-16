// The early warning of the STET page: a language that has no Bible text in the catalog is flagged when it is chosen, and one that has a Bible (vi) is not. The check, the fetch and the
// stores are the kit's (frontend-kit/src/noBible.test.ts); this file checks STET's own route, stores and message.
import { afterEach, describe, expect, it, vi } from 'vitest'
import { get } from 'svelte/store'
import { languagesLackingBibleStore, loadNoBibleLanguages, noBibleLanguagesStore } from './stores/NoBibleStore'
import { lang0CodeAndNameStore, lang1CodeAndNameStore } from './stores/LanguagesStore'
import stet from '../../../../crates/doc-l10n/catalog/web/stet/en.json'
import generatePage from '../../routes/stet/settings/GenerateDocument.svelte?raw'
import warningComponent from './NoBibleWarning.svelte?raw'

// what the API answered for the product owner's catalog: Papuan Malay has only tn, tq and tw
const WITHOUT_BIBLE = ['pmy']

describe('the store of the page', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
    noBibleLanguagesStore.set([])
    lang0CodeAndNameStore.set('')
    lang1CodeAndNameStore.set('')
  })

  it('warns when the target chosen is Papuan Malay and not when it is Vietnamese', () => {
    noBibleLanguagesStore.set(WITHOUT_BIBLE)
    lang0CodeAndNameStore.set('vi, Tiếng Việt (Vietnamese)')
    expect(get(languagesLackingBibleStore)).toEqual([])
    lang1CodeAndNameStore.set('pmy, Papuan Malay')
    expect(get(languagesLackingBibleStore)).toEqual([['pmy', 'Papuan Malay']])
    lang1CodeAndNameStore.set('en, English')
    expect(get(languagesLackingBibleStore)).toEqual([])
  })

  it("asks STET's route once and keeps what it answers", async () => {
    const ok = vi.fn(async () => new Response(JSON.stringify({ lang_codes: ['pmy', 'xyz'] }), { status: 200 }))
    vi.stubGlobal('fetch', ok)
    await loadNoBibleLanguages('http://api')
    await loadNoBibleLanguages('http://api')
    expect(get(noBibleLanguagesStore)).toEqual(['pmy', 'xyz'])
    expect(ok).toHaveBeenCalledTimes(1)
    expect(ok).toHaveBeenCalledWith('http://api/stet/languages_without_bible')
  })
})

describe('the words', () => {
  it('say, in the words the product owner agreed, that the cells will be empty (a notice: the document can still be made)', () => {
    expect(stet.stet_no_bible).toBe('No Bible text was found for this language; its cells will be empty.')
    expect(stet.stet_no_bible).not.toContain('cannot')
  })
})

describe('the page', () => {
  it('shows the quiet note (not the blocking alert) and does not gate Generate on it', () => {
    expect(warningComponent).toContain('blocking={false}')
    expect(generatePage).toContain('<NoBibleWarning />')
    // the store that gated the button is not read by the Generate page any more (a language with no Bible text still makes a document)
    expect(generatePage).not.toContain('languagesLackingBibleStore')
  })
})
