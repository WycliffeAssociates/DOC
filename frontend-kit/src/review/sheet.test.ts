// Review mode (spike): the answers file and the answers kept in the browser, on the real draft catalog of the platform.
import { readdirSync, readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { DESCRIBED, HEADINGS, isAnswered, isPunctuationOnly, loadAnswers, NO_PLACE_FOUND, ordered, PLACES, placeholders, pluralView, progress, saveAnswers, toCsv, visibleChars, WEB_PLACES, whereAppears } from './sheet'
import type { Answers, Word } from './sheet'
import { EN } from './strings'

const catalog = resolve(dirname(fileURLToPath(import.meta.url)), '../../../crates/doc-l10n/catalog')
const readJson = (rel: string): Record<string, string> => {
  try {
    return JSON.parse(readFileSync(resolve(catalog, rel), 'utf8')) as Record<string, string>
  } catch {
    return {}
  }
}

/** The words of a language as the review sheets list them: every drafted message that has an English source (document labels, then the four web areas). */
function realWords(lang: string): Word[] {
  const out: Word[] = []
  const en = readJson('en.json')
  for (const [id, draft] of Object.entries(readJson(`draft/${lang}.json`))) if (en[id] !== undefined) out.push({ id, kind: 'document', english: en[id], draft })
  for (const area of ['doc', 'passages', 'stet', 'common']) {
    const enWeb = readJson(`web/${area}/en.json`)
    for (const [id, draft] of Object.entries(readJson(`web/${area}/draft/${lang}.json`))) if (enWeb[id] !== undefined) out.push({ id, kind: 'web', english: enWeb[id], draft })
  }
  return out
}

/** A small reader of the csv the file holds (quotes, doubled quotes, line breaks inside a field), to read the file back without the writer's help. */
function parseCsv(text: string): string[][] {
  const rows: string[][] = []
  let row: string[] = []
  let cur = ''
  let quoted = false
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]
    if (quoted) {
      if (ch === '"' && text[i + 1] === '"') (cur += '"'), i++
      else if (ch === '"') quoted = false
      else cur += ch
    } else if (ch === '"') quoted = true
    else if (ch === ',') (row.push(cur), (cur = ''))
    else if (ch === '\r' && text[i + 1] === '\n') (row.push(cur), rows.push(row), (row = []), (cur = ''), i++)
    else cur += ch
  }
  return rows
}

describe('the answers file', () => {
  const words = realWords('fr')

  it('the real French drafts are 34 document words and 316 page words, as the review sheets say', () => {
    expect(words.filter((w) => w.kind === 'document')).toHaveLength(34)
    expect(words.filter((w) => w.kind === 'web')).toHaveLength(316)
  })

  it('starts with a byte order mark and the exact headings of the review sheet, one row per word, lines ending in CRLF', () => {
    const csv = toCsv(words, {})
    expect(csv.charCodeAt(0)).toBe(0xfeff)
    const rows = parseCsv(csv.slice(1))
    expect(rows[0]).toEqual(['message id', 'where it appears', 'English source', 'machine draft', 'notes for reviewer', 'approve?', 'corrected text'])
    expect(rows[0]).toEqual([...HEADINGS])
    expect(rows).toHaveLength(351)
    expect(rows.every((r) => r.length === 7)).toBe(true)
    expect(new Set(rows.slice(1).map((r) => r[0])).size).toBe(350)
    expect(csv.endsWith('\r\n')).toBe(true)
    // no answer: nothing approved, no corrected wording
    expect(rows.slice(1).every((r) => r[5] === '' && r[6] === '')).toBe(true)
    // the English and draft cells are the catalog's, character for character (the approve script checks them)
    for (const r of rows.slice(1)) {
      const w = words.find((x) => x.id === r[0])
      expect(r[2]).toBe(w?.english)
      expect(r[3]).toBe(w?.draft)
    }
  })

  it('Looks good is yes, Change it is yes with the wording, Skip and an empty change are empty', () => {
    const [a, b, c, d, e] = ordered(words)
    if (!a || !b || !c || !d || !e) throw new Error('too few words')
    const answers: Answers = { [a.id]: { choice: 'good' }, [b.id]: { choice: 'change', text: '  Mon "texte", avec virgule\net ligne  ' }, [c.id]: { choice: 'skip' }, [d.id]: { choice: 'change', text: '   ' } }
    const rows = parseCsv(toCsv(words, answers).slice(1))
    const by = (id: string) => rows.find((r) => r[0] === id) ?? []
    expect([by(a.id)[5], by(a.id)[6]]).toEqual(['yes', ''])
    expect([by(b.id)[5], by(b.id)[6]]).toEqual(['yes', 'Mon "texte", avec virgule\net ligne'])
    expect([by(c.id)[5], by(c.id)[6]]).toEqual(['', ''])
    expect([by(d.id)[5], by(d.id)[6]]).toEqual(['', ''])
    expect([by(e.id)[5], by(e.id)[6]]).toEqual(['', ''])
    expect(progress(words, answers)).toEqual({ done: 2, total: 350 })
  })

  it('the words printed in documents come first and each group is ordered by where it appears, then by id (the order of the sheets)', () => {
    const o = ordered(words)
    const firstWeb = o.findIndex((w) => w.kind === 'web')
    expect(o.slice(0, firstWeb).every((w) => w.kind === 'document')).toBe(true)
    expect(o.slice(firstWeb).every((w) => w.kind === 'web')).toBe(true)
    const keys = o.slice(firstWeb).map((w) => `${whereAppears(w)}\u0000${w.id}`)
    expect(keys).toEqual([...keys].sort())
  })

  it('the note about curly brackets is on exactly the words that have them', () => {
    const rows = parseCsv(toCsv(words, {}).slice(1)).slice(1)
    for (const r of rows) expect(r[4] !== '').toBe((r[2] ?? '').includes('{'))
  })
})

describe('words and pieces', () => {
  it('lists the pieces a reviewer must keep, plural variables included', () => {
    expect(placeholders('Hello {name}, {count, plural, one {# book} other {# books}} in {n}')).toEqual(['count', 'n', 'name'])
    expect(placeholders('Plain')).toEqual([])
  })
  it('an answer counts when it says good, or change with a wording', () => {
    expect(isAnswered({ choice: 'good' })).toBe(true)
    expect(isAnswered({ choice: 'change', text: 'x' })).toBe(true)
    expect(isAnswered({ choice: 'change', text: ' ' })).toBe(false)
    expect(isAnswered({ choice: 'skip' })).toBe(false)
    expect(isAnswered(undefined)).toBe(false)
  })
})

describe('kept in the browser', () => {
  function memory() {
    const data: Record<string, string> = {}
    return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => void (data[k] = v) }
  }

  it('saves and loads answers per language, and survives a reload', () => {
    const store = memory()
    const answers: Answers = { a: { choice: 'good' }, b: { choice: 'change', text: 'x' } }
    expect(saveAnswers(store, 'fr', answers)).toBe(true)
    expect(loadAnswers(store, 'fr')).toEqual(answers)
    expect(loadAnswers(store, 'nl')).toEqual({})
  })

  it('a damaged value, a wrong shape or blocked storage gives no answers and does not throw', () => {
    const store = memory()
    store.setItem('doc.review.answers.v1.fr', '{broken')
    expect(loadAnswers(store, 'fr')).toEqual({})
    store.setItem('doc.review.answers.v1.fr', '[1,2]')
    expect(loadAnswers(store, 'fr')).toEqual({})
    store.setItem('doc.review.answers.v1.fr', JSON.stringify({ a: { choice: 'maybe' }, b: 3, c: { choice: 'skip' } }))
    expect(loadAnswers(store, 'fr')).toEqual({ c: { choice: 'skip' } })
    const blocked = { getItem: () => { throw new Error('blocked') }, setItem: () => { throw new Error('blocked') } }
    expect(loadAnswers(blocked, 'fr')).toEqual({})
    expect(saveAnswers(blocked, 'fr', {})).toBe(false)
    expect(saveAnswers(null, 'fr', {})).toBe(false)
  })

  it('names where a word appears in plain words', () => {
    expect(whereAppears({ id: 'doc_basket_book', kind: 'web' })).toBe('DOC pages')
    expect(whereAppears({ id: 'common_finding_x', kind: 'web' })).toContain('note about the document')
    expect(whereAppears({ id: 'doc_resource_type_x', kind: 'web' })).toContain('resource types')
    expect(whereAppears({ id: 'whatever', kind: 'document' })).toContain('Word file')
  })
})

describe('entries that do not say what they are', () => {
  const english = (): [string, string][] => ['en.json', ...['doc', 'passages', 'stet', 'common'].map((a) => `web/${a}/en.json`)].flatMap((f) => Object.entries(readJson(f)))

  it('every English label that is only punctuation or whitespace has a description (add one in strings.ts and DESCRIBED when a new one appears)', () => {
    const bare = english().filter(([, text]) => isPunctuationOnly(text))
    expect(bare.map(([id]) => id)).toContain('common_list_separator')
    for (const [id] of bare) {
      const key = DESCRIBED[id]
      expect(key, `${id} is only punctuation and has no description`).toBeDefined()
      if (key) expect(EN[key].trim().length).toBeGreaterThan(10)
    }
  })

  it('every described id is a real English label, and its description is a string of the review screens', () => {
    const ids = new Set(english().map(([id]) => id))
    for (const [id, key] of Object.entries(DESCRIBED)) {
      expect(ids.has(id), id).toBe(true)
      expect(key in EN, key).toBe(true)
    }
    expect(EN.review_describe_common_list_separator).toBe('Punctuation placed between items in a list.')
  })

  it('shows the characters in quotes with the spaces visible', () => {
    expect(visibleChars(', ')).toBe('“,␣”')
    expect(visibleChars('፣ ')).toBe('“፣␣”')
    expect(visibleChars('\u00a0|\t')).toBe('“⍽|→”')
    expect(isPunctuationOnly(', ')).toBe(true)
    expect(isPunctuationOnly('، ')).toBe(true)
    expect(isPunctuationOnly('English')).toBe(false)
    expect(isPunctuationOnly('{count}')).toBe(false)
  })

  it('the answers file is unchanged by the descriptions: the separator row carries its own where-text and text as before', () => {
    const w: Word = { id: 'common_list_separator', kind: 'document', english: ', ', draft: '، ' }
    const rows = parseCsv(toCsv([w], {}).slice(1))
    expect(rows[1]).toEqual(['common_list_separator', 'Document words (printed in the Word file and the PDF)', ', ', '، ', '', '', ''])
  })
})

describe('the place of a document word and the plural messages', () => {
  const drafted = (): string[] => {
    const ids = new Set<string>()
    for (const f of readdirSync(resolve(catalog, 'draft'))) for (const id of Object.keys(readJson(`draft/${f}`))) ids.add(id)
    return [...ids]
  }
  const everyText = (): [string, string][] => {
    const out: [string, string][] = []
    for (const f of ['en.json', ...['doc', 'passages', 'stet', 'common'].map((a) => `web/${a}/en.json`)]) out.push(...Object.entries(readJson(f)))
    for (const a of ['doc', 'passages', 'stet', 'common']) for (const f of readdirSync(resolve(catalog, `web/${a}/draft`))) out.push(...Object.entries(readJson(`web/${a}/draft/${f}`)))
    for (const f of readdirSync(resolve(catalog, 'draft'))) out.push(...Object.entries(readJson(`draft/${f}`)))
    return out.filter(([, v]) => typeof v === 'string')
  }

  it('every document word that any language drafts has its place, and every place is a string of the review screens', () => {
    const english = readJson('en.json')
    for (const id of drafted().filter((x) => english[x] !== undefined)) expect(PLACES[id], `${id} has no place`).toBeDefined()
    for (const [id, key] of Object.entries(PLACES)) {
      expect(english[id], `${id} is not an English document word`).toBeDefined()
      expect(key in EN, key).toBe(true)
    }
  })

  it('every message with a plural, in English or in any draft, is read into its forms (and none is left raw by a new shape)', () => {
    const plural = everyText().filter(([, v]) => /\{\s*\w+\s*,\s*plural\s*,/.test(v))
    expect(plural.length).toBeGreaterThan(50)
    for (const [id, text] of plural) {
      const view = pluralView(text)
      expect(view, `${id}: ${text}`).not.toBeNull()
      expect(view?.forms.length).toBeGreaterThan(0)
      for (const f of view?.forms ?? []) expect(f.text).not.toMatch(/plural\s*,/)
    }
  })

  it('the drafts of every language use only the six CLDR categories and exact numbers, so every form has a label', () => {
    const seen = new Set<string>()
    for (const [, text] of everyText()) for (const f of pluralView(text)?.forms ?? []) seen.add(f.exact ? '=N' : f.category)
    expect([...seen].filter((c) => !['zero', 'one', 'two', 'few', 'many', 'other', '=N'].includes(c))).toEqual([])
    for (const c of ['zero', 'one', 'two', 'few', 'many', 'other']) expect(`review_plural_${c}` in EN, c).toBe(true)
    const arabic = pluralView(readJson('web/common/draft/arb.json').common_findings_note ?? '')
    expect(arabic?.forms.map((f) => f.category)).toEqual(['zero', 'one', 'two', 'few', 'many', 'other'])
  })

  it('reads forms in the whole sentence, keeps the pieces, and handles the exact number', () => {
    const v = pluralView('Acquiring and analyzing books available for {count, plural, =0 {language} one {language} other {languages}} chosen, please be patient')
    expect(v?.name).toBe('count')
    expect(v?.forms.map((f) => [f.category, f.exact, f.value])).toEqual([['=0', true, '0'], ['one', false, ''], ['other', false, '']])
    expect(v?.forms[2]?.text).toBe('Acquiring and analyzing books available for languages chosen, please be patient')
    const n = pluralView('{count, plural, one {# note about this document} other {# notes about this document}}')
    expect(n?.forms.map((f) => f.text)).toEqual(['# note about this document', '# notes about this document'])
    expect(pluralView('{lang} has {count, plural, one {# book} few {# books} many {# many} other {# b}} in {x}')?.forms.map((f) => f.category)).toEqual(['one', 'few', 'many', 'other'])
    expect(pluralView('({count}) items hidden')).toBeNull()
    expect(pluralView('Plain')).toBeNull()
    expect(pluralView('{a, plural, one {x} other {y}} {b, plural, one {x} other {y}}')).toBeNull()
    expect(pluralView('{a, plural, one {x')).toBeNull()
  })

  it('doc_items_hidden: plain English with a plural draft; passages_items_hidden: plain in both; passages_loading_books: an exact selector in English', () => {
    const web = (area: string) => readJson(`web/${area}/en.json`)
    expect(pluralView(web('doc').doc_items_hidden ?? '')).toBeNull()
    expect(pluralView(web('passages').passages_items_hidden ?? '')).toBeNull()
    expect(pluralView(web('passages').passages_loading_books ?? '')?.forms[0]?.category).toBe('=0')
    const drafts = readdirSync(resolve(catalog, 'web/doc/draft')).map((f) => readJson(`web/doc/draft/${f}`).doc_items_hidden ?? '')
    expect(drafts.some((d) => pluralView(d) !== null)).toBe(true)
    expect(drafts.some((d) => pluralView(d) === null)).toBe(true)
    expect(pluralView(readJson('web/passages/draft/fr.json').passages_items_hidden ?? '')).toBeNull()
    expect(pluralView(readJson('web/doc/draft/fr.json').doc_items_hidden ?? '')).not.toBeNull()
  })
})

describe('the place of a web word (the page or step that shows it)', () => {
  const AREAS = ['All three apps', 'DOC pages', 'Passages pages', 'STET pages']
  const areas = ['doc', 'passages', 'stet', 'common']
  /** Every web word that any language drafts (a drafted message that has an English source), with its English text. */
  const draftedWeb = (): Map<string, string> => {
    const out = new Map<string, string>()
    for (const area of areas) {
      const en = readJson(`web/${area}/en.json`)
      for (const f of readdirSync(resolve(catalog, `web/${area}/draft`))) for (const id of Object.keys(readJson(`web/${area}/draft/${f}`))) if (en[id] !== undefined) out.set(id, en[id])
    }
    return out
  }
  const english = (): Record<string, string> => Object.assign({}, ...areas.map((a) => readJson(`web/${a}/en.json`)))
  const areaOnly = (id: string): boolean => AREAS.includes(whereAppears({ id, kind: 'web' }))

  it('every web word that any language drafts has a place, or is on the short list of words with no use found (add one of the two when a new word appears)', () => {
    const words = draftedWeb()
    expect(words.size).toBeGreaterThan(300)
    const missing = [...words.keys()].filter((id) => areaOnly(id) && WEB_PLACES[id] === undefined && !NO_PLACE_FOUND.includes(id))
    expect(missing, `no place and not on the list of words with no use found: ${missing.join(', ')}`).toEqual([])
  })

  it('every place is the place of a real web word that the area text does not already name, and is a string of the review screens', () => {
    const real = english()
    for (const [id, key] of Object.entries(WEB_PLACES)) {
      expect(real[id], `${id} is not an English web word`).toBeDefined()
      expect(areaOnly(id), `${id} is already named by its area text`).toBe(true)
      expect(PLACES[id], `${id} is a document word's place as well`).toBeUndefined()
      expect(key in EN, key).toBe(true)
      expect(key).toBe(`review_place_${id}`)
    }
  })

  it('the short list of words with no use found is short, holds real web words, and does not hold a word that has a place', () => {
    expect(NO_PLACE_FOUND.length).toBeLessThanOrEqual(5)
    const real = english()
    for (const id of NO_PLACE_FOUND) {
      expect(real[id], `${id} is not an English web word`).toBeDefined()
      expect(WEB_PLACES[id], `${id} has a place and is also on the list`).toBeUndefined()
    }
  })

  it('every place string of the review screens belongs to a word (no string is left without one)', () => {
    const used = new Set<string>([...Object.values(PLACES), ...Object.values(WEB_PLACES)])
    const unused = Object.keys(EN).filter((k) => k.startsWith('review_place_') && !used.has(k as never))
    expect(unused).toEqual([])
  })

  it('the places read as the page or step of the app, and a word shared by the apps names them', () => {
    const text = (id: string) => EN[WEB_PLACES[id] as keyof typeof EN]
    expect(text('doc_select_languages')).toMatch(/^DOC, step 1 Languages/)
    expect(text('passages_add_passages')).toMatch(/^Passages, step 2 Passages/)
    expect(text('stet_select_source_language')).toMatch(/^STET, step 1 Source language/)
    expect(text('common_back')).toMatch(/^All three apps/)
    for (const id of Object.keys(WEB_PLACES)) {
      expect(text(id), id).toMatch(/^(All three apps|DOC|Passages|STET|The error box|The heading of the error box|Passages and STET)/)
      expect(text(id).endsWith('.'), id).toBe(true)
    }
  })
})
