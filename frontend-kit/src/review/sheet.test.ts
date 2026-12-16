// Review mode (spike): the answers file and the answers kept in the browser, on the real draft catalog of the platform.
import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { HEADINGS, isAnswered, loadAnswers, ordered, placeholders, progress, saveAnswers, toCsv, whereAppears } from './sheet'
import type { Answers, Word } from './sheet'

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
