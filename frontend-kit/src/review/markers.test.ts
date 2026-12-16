// Review mode (spike): the marks on drafted words, the catalog and the language list a review session reads.
import { describe, expect, it } from 'vitest'
import { hasMark, mark, parse } from './markers'
import { reviewCatalog, reviewLanguages } from './start'
import { formatMessage } from '../l10n/messages'
import type { Word } from './sheet'

describe('marks', () => {
  it('a marked message formats as the message does, and the mark is found again with its place', () => {
    const source = '{count, plural, one {# livre} other {# livres}}'
    const text = formatMessage(mark(7, source), 'fr', { count: 2 }) ?? ''
    expect(hasMark(text)).toBe(true)
    expect(parse(text)).toEqual({ plain: '2 livres', spans: [{ index: 7, start: 0, end: 8 }] })
  })

  it('a text with no mark is returned as it is', () => {
    expect(parse('Livre')).toEqual({ plain: 'Livre', spans: [] })
    expect(hasMark('Livre')).toBe(false)
  })

  it('a word inside another word, and a word beside plain text, keep their own places', () => {
    const text = `${mark(1, `Voir ${mark(2, 'livre')} ici`)} et ${mark(3, 'fin')}`
    const { plain, spans } = parse(text)
    expect(plain).toBe('Voir livre ici et fin')
    expect(spans).toEqual([
      { index: 1, start: 0, end: 'Voir livre ici'.length },
      { index: 2, start: 5, end: 10 },
      { index: 3, start: 'Voir livre ici et '.length, end: plain.length }
    ])
  })

  it('a broken mark is dropped and the text kept', () => {
    expect(parse('\u2063x\u2064abc\u2062').plain).toBe('xabc')
    expect(parse('abc\u2062def').plain).toBe('abcdef')
  })
})

const words: Word[] = [
  { id: 'doc_a', kind: 'web', english: 'Book', draft: 'Livre' },
  { id: 'common_tw_link_out', kind: 'document', english: 'Online {url}', draft: 'En ligne {url}' },
  { id: 'stet_b', kind: 'web', english: 'Go', draft: 'Aller' }
]

describe('the catalog and the language list of a review session', () => {
  it('adds the drafted page words, marked with their index in the list, to what the server serves; a document word is not a page word', () => {
    const served = { requested: 'fr', language: 'fr', approval: 'required', version: 'abc', messages: { common_ok: 'OK' } }
    const out = reviewCatalog(served, 'fr', words)
    expect(out.language).toBe('fr')
    expect(Object.keys(out.messages ?? {}).sort()).toEqual(['common_ok', 'doc_a', 'stet_b'])
    expect(out.messages?.common_ok).toBe('OK')
    expect(parse(out.messages?.doc_a ?? '')).toEqual({ plain: 'Livre', spans: [{ index: 0, start: 0, end: 5 }] })
    expect(parse(out.messages?.stet_b ?? '').spans[0]?.index).toBe(2)
  })

  it('works when the server has nothing for the language', () => {
    expect(Object.keys(reviewCatalog(null, 'fr', words).messages ?? {})).toEqual(['doc_a', 'stet_b'])
  })

  it('offers the language under review when the server (under `required`) offers English alone, and does not add it twice', () => {
    expect(reviewLanguages({ approval: 'required', languages: [{ code: 'en', name: 'English' }] }, 'fr').languages).toEqual([{ code: 'en', name: 'English' }, { code: 'fr', name: 'fr' }])
    const twice = reviewLanguages({ languages: [{ code: 'en', name: 'English' }, { code: 'fr', name: 'Français' }] }, 'fr').languages
    expect(twice.filter((l) => l.code === 'fr')).toHaveLength(1)
    expect(twice.find((l) => l.code === 'fr')?.name).toBe('Français')
    expect(reviewLanguages(null, 'fr').languages.map((l) => l.code)).toEqual(['en', 'fr'])
  })
})
