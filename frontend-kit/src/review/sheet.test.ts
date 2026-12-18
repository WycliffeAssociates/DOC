// Review mode: the answers file and the answers kept in the browser, on the real draft catalog of the platform.
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { answerState, answerTo, clearAnswers, currentAnswer, DESCRIBED, describedAs, fillNumber, HEADINGS, HINT_KEY, hintSeen, isAnswered, isAnswersKey, isPunctuationOnly, KEY, loadAnswers, markHintSeen, NO_PLACE_FOUND, NOTE_ANSWERED_FOR, NOTE_CURLY, NOTE_PLACE, NOTE_SEPARATOR, NOTE_WHAT, numberIn, OLD_KEY, ordered, PLACES, placeholders, placeOf, pluralNumbers, pluralRulesOf, pluralView, progress, reviewerNote, stampOf, tabAnswers, toCsv, visibleChars, WEB_PLACES, whereAppears } from './sheet'
import type { Answer, Answers, TabAnswers, Word } from './sheet'
import { EN, s } from './strings'

const catalog = resolve(dirname(fileURLToPath(import.meta.url)), '../../../crates/doc-l10n/catalog')
const readJson = (rel: string): Record<string, string> => {
  try {
    return JSON.parse(readFileSync(resolve(catalog, rel), 'utf8')) as Record<string, string>
  } catch {
    return {}
  }
}

/** The hash the server sends with a word (`doc_l10n::source_hash`, `ci/approve_labels.py` `source_hash`): the first 8 hex digits of the SHA-256 of the text. */
const hashOf = (text: string): string => createHash('sha256').update(text, 'utf8').digest('hex').slice(0, 8)

/** A word as the server sends it: with the hash of its English and of its draft. */
function word(id: string, kind: Word['kind'], english: string, draft: string): Word {
  return { id, kind, english, draft, english_hash: hashOf(english), draft_hash: hashOf(draft) }
}

/** The words of a language as the review sheets list them: every drafted message that has an English source (document labels, then the four web areas). */
function realWords(lang: string): Word[] {
  const out: Word[] = []
  const en = readJson('en.json')
  for (const [id, draft] of Object.entries(readJson(`draft/${lang}.json`))) if (en[id] !== undefined) out.push(word(id, 'document', en[id], draft))
  for (const area of ['doc', 'passages', 'stet', 'common']) {
    const enWeb = readJson(`web/${area}/en.json`)
    for (const [id, draft] of Object.entries(readJson(`web/${area}/draft/${lang}.json`))) if (enWeb[id] !== undefined) out.push(word(id, 'web', enWeb[id], draft))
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

  it('the real French drafts are 34 document words and 320 page words, as the review sheets say', () => {
    expect(words.filter((w) => w.kind === 'document')).toHaveLength(34)
    expect(words.filter((w) => w.kind === 'web')).toHaveLength(320)
  })

  it('starts with a byte order mark and the exact headings of the review sheet, one row per word, lines ending in CRLF', () => {
    const csv = toCsv(words, {})
    expect(csv.charCodeAt(0)).toBe(0xfeff)
    const rows = parseCsv(csv.slice(1))
    expect(rows[0]).toEqual(['message id', 'where it appears', 'English source', 'machine draft', 'notes for reviewer', 'approve?', 'corrected text'])
    expect(rows[0]).toEqual([...HEADINGS])
    expect(rows).toHaveLength(355)
    expect(rows.every((r) => r.length === 7)).toBe(true)
    expect(new Set(rows.slice(1).map((r) => r[0])).size).toBe(354)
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
    // changed: each answer is now an answer to its word (`answerTo`: it carries the hashes of the word's text); what the file and the count say is as before
    const answers: Answers = { [a.id]: answerTo(a, 'good'), [b.id]: answerTo(b, 'change', '  Mon "texte", avec virgule\net ligne  '), [c.id]: answerTo(c, 'skip'), [d.id]: answerTo(d, 'change', '   ') }
    const rows = parseCsv(toCsv(words, answers).slice(1))
    const by = (id: string) => rows.find((r) => r[0] === id) ?? []
    expect([by(a.id)[5], by(a.id)[6]]).toEqual(['yes', ''])
    // changed from the trimmed wording ('Mon "texte", avec virgule\net ligne'): a corrected text is written exactly as the reviewer left it, the spaces at its ends included (PL-2)
    expect([by(b.id)[5], by(b.id)[6]]).toEqual(['yes', '  Mon "texte", avec virgule\net ligne  '])
    expect([by(c.id)[5], by(c.id)[6]]).toEqual(['', ''])
    expect([by(d.id)[5], by(d.id)[6]]).toEqual(['', ''])
    expect([by(e.id)[5], by(e.id)[6]]).toEqual(['', ''])
    expect(progress(words, answers)).toEqual({ done: 2, total: 354 })
  })

  it('the words printed in documents come first and each group is ordered by where it appears, then by id (the order of the sheets)', () => {
    const o = ordered(words)
    const firstWeb = o.findIndex((w) => w.kind === 'web')
    expect(o.slice(0, firstWeb).every((w) => w.kind === 'document')).toBe(true)
    expect(o.slice(firstWeb).every((w) => w.kind === 'web')).toBe(true)
    const keys = o.slice(firstWeb).map((w) => `${whereAppears(w)}\u0000${w.id}`)
    expect(keys).toEqual([...keys].sort())
  })

  // changed from "the notes cell is not empty exactly when the English has curly brackets" (the cell then held only that note): the cell now also holds the place of the word, so what is
  // asserted is that the note about curly brackets is in the cell exactly when the English has them, first, as before
  it('the note about curly brackets is on exactly the words that have them, and comes first in the notes cell', () => {
    const rows = parseCsv(toCsv(words, {}).slice(1)).slice(1)
    for (const r of rows) {
      expect((r[4] ?? '').includes(NOTE_CURLY)).toBe((r[2] ?? '').includes('{'))
      if ((r[2] ?? '').includes('{')) expect((r[4] ?? '').startsWith(NOTE_CURLY + NOTE_SEPARATOR + NOTE_PLACE)).toBe(true)
    }
  })

  it('the notes cell of every row holds the place the screen shows under "Where it appears", for a sample of words and for every word', () => {
    const rows = parseCsv(toCsv(words, {}).slice(1)).slice(1)
    const by = (id: string): string[] => rows.find((r) => r[0] === id) ?? []
    // a document word with a certain place, and its generic area text still in the second column
    expect(by('doc_page_footer')[4]).toBe(`${NOTE_CURLY}${NOTE_SEPARATOR}${NOTE_PLACE}Page footer of the Word file and the PDF: the page number.`) // its English has {page}: the curly-bracket note first, as before
    expect(by('doc_page_footer')[1]).toBe('Document words (printed in the Word file and the PDF)')
    // a document word with a place and a description (the separator): the place, then what it is; no curly-bracket note (its English has none)
    expect(by('common_list_separator')[4]).toBe(`${NOTE_PLACE}${s('review_place_common_list_separator')}${NOTE_SEPARATOR}${NOTE_WHAT}Punctuation placed between items in a list.`)
    // a web word with a place of its own, and the area text of the second column
    expect(by('doc_select_languages')[1]).toBe('DOC pages')
    expect(by('doc_select_languages')[4]).toBe(NOTE_PLACE + 'DOC, step 1 Languages: the page heading.')
    // the two language-name entries: place and description
    expect(by('common_language_name')[4]).toBe(`${NOTE_PLACE}${placeOf({ id: 'common_language_name', kind: 'web' })}${NOTE_SEPARATOR}${NOTE_WHAT}The language's name written in that language.`)
    expect(by('common_language_english_name')[4]).toContain(`${NOTE_WHAT}The language's name written in English.`)
    // a word whose place is the area itself (a finding note) keeps that text as its place
    expect(by('common_findings_note')[4]).toContain(NOTE_PLACE)
    // every row: the place is exactly what the screen shows, and the description is there for exactly the described entries; nothing else is in the cell
    for (const w of words) {
      const note = by(w.id)[4] ?? ''
      expect(note, w.id).toBe(reviewerNote(w))
      expect(note, w.id).toContain(NOTE_PLACE + placeOf(w))
      expect(note.includes(NOTE_WHAT), w.id).toBe(w.id in DESCRIBED)
      if (w.id in DESCRIBED) expect(note, w.id).toContain(NOTE_WHAT + (describedAs(w.id) ?? 'missing'))
      // the one thing the approve script looks for in this column (a row answered no whose note starts with "better:")
      expect(note.toLowerCase().startsWith('better:'), w.id).toBe(false)
    }
  })

  it('the other columns, their order and the order of the rows are as they were: only the notes cell gained text', () => {
    const find = (id: string): Word => {
      const w = words.find((x) => x.id === id)
      if (!w) throw new Error(`no word ${id}`)
      return w
    }
    // changed: the two answers are answers to their words (`answerTo`); the expectations are as before
    const answers: Answers = { doc_page_footer: answerTo(find('doc_page_footer'), 'good'), doc_select_languages: answerTo(find('doc_select_languages'), 'change', 'Choisir') }
    const rows = parseCsv(toCsv(words, answers).slice(1)).slice(1)
    expect(rows.map((r) => r[0])).toEqual(ordered(words).map((w) => w.id))
    for (const r of rows) {
      const w = words.find((x) => x.id === r[0])
      if (!w) throw new Error(`no word ${r[0]}`)
      expect([r[1], r[2], r[3]]).toEqual([whereAppears(w), w.english, w.draft])
    }
    const by = (id: string): string[] => rows.find((r) => r[0] === id) ?? []
    expect([by('doc_page_footer')[5], by('doc_page_footer')[6]]).toEqual(['yes', ''])
    expect([by('doc_select_languages')[5], by('doc_select_languages')[6]]).toEqual(['yes', 'Choisir'])
  })

  it('no place or description holds the separator of the notes cell, so the parts can be told apart', () => {
    for (const w of words) {
      expect(placeOf(w), w.id).not.toContain(NOTE_SEPARATOR)
      expect(describedAs(w.id) ?? '', w.id).not.toContain(NOTE_SEPARATOR)
    }
    expect(NOTE_CURLY).not.toContain(NOTE_SEPARATOR)
  })
})

// PL-1 of the second review: an answer is an answer to the text it was given for, not to the message id
describe('an answer belongs to the text it was given for', () => {
  function memory(extra: Record<string, string> = {}) {
    const data: Record<string, string> = { ...extra }
    return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => void (data[k] = v), removeItem: (k: string) => void delete data[k] }
  }
  // the text of `stet_no_bible` before and after commit 1bd7d751, which changed the English and every draft under the same id
  const before = word('stet_no_bible', 'web', '{language} has no Bible text in our catalog, so a STET document cannot be made with it. Please choose another language.', "{language} n'a pas de texte de la Bible dans notre catalogue, donc un document STET ne peut pas être créé avec cette langue. Veuillez choisir une autre langue.")
  const now = word('stet_no_bible', 'web', 'No Bible text was found for this language; its cells will be empty.', "Aucun texte de la Bible n'a été trouvé pour cette langue ; ses cellules seront vides.")
  const row = (words: Word[], answers: Answers): string[] => parseCsv(toCsv(words, answers).slice(1))[1] ?? []

  it('an answer given for one draft is not carried over to another draft of the same id (the test of the review report: the answer was stored before the fix, by id alone)', () => {
    const storage = memory({ 'doc.review.answers.v1.fr': JSON.stringify({ stet_no_bible: { choice: 'good' } }) })
    const answers = loadAnswers(storage, 'fr')
    expect(row([now], answers)[5]).toBe('') // before the fix: 'yes'
    expect(progress([now], answers)).toEqual({ done: 0, total: 1 })
    expect(answerState(now, answers.stet_no_bible)).toBe('unchecked')
  })

  it('Looks good for one English and draft is not written beside another English and draft, is not counted, and the card can say why', () => {
    const storage = memory()
    tabAnswers(() => storage, 'fr').set('stet_no_bible', answerTo(before, 'good'))
    // while the text is the one the reviewer saw, the answer stands
    expect([row([before], loadAnswers(storage, 'fr'))[5], progress([before], loadAnswers(storage, 'fr')).done]).toEqual(['yes', 1])
    // after the deploy that changed the text of the id, it does not
    const answers = loadAnswers(storage, 'fr')
    expect([row([now], answers)[5], row([now], answers)[6]]).toEqual(['', ''])
    expect(progress([now], answers)).toEqual({ done: 0, total: 1 })
    expect(currentAnswer(now, answers)).toBeUndefined()
    expect(answerState(now, answers.stet_no_bible)).toBe('changed')
    expect(answerState(before, answers.stet_no_bible)).toBe('current')
    expect(answerState(now, undefined)).toBe('none')
  })

  it('a corrected wording written for one text is not offered for another, and is kept for the reviewer to use again', () => {
    const storage = memory()
    tabAnswers(() => storage, 'fr').set('stet_no_bible', answerTo(before, 'change', "{language} n'a pas de Bible."))
    const answers = loadAnswers(storage, 'fr')
    expect([row([now], answers)[5], row([now], answers)[6]]).toEqual(['', ''])
    expect(answers.stet_no_bible?.text).toBe("{language} n'a pas de Bible.") // still there: the card shows it in the box
    // the reviewer answers again for the text as it is now: the new answer counts
    const again: Answers = { ...answers, stet_no_bible: answerTo(now, 'change', 'Aucune Bible pour cette langue ; cellules vides.') }
    expect([row([now], again)[5], row([now], again)[6]]).toEqual(['yes', 'Aucune Bible pour cette langue ; cellules vides.'])
    expect(progress([now], again).done).toBe(1)
  })

  it('a change of the draft alone, or of the English alone, is a change; a Skip for another text is not a Skip of this one', () => {
    const base = word('doc_title', 'document', 'Title', 'Titre')
    const otherDraft = word('doc_title', 'document', 'Title', 'Intitulé')
    const otherEnglish = word('doc_title', 'document', 'Heading', 'Titre')
    const endSpace = word('doc_title', 'document', 'Title', 'Titre ')
    const good: Answers = { doc_title: answerTo(base, 'good') }
    for (const w of [otherDraft, otherEnglish, endSpace]) {
      expect(answerState(w, good.doc_title), w.english + w.draft).toBe('changed')
      expect(row([w], good)[5]).toBe('')
    }
    expect(row([base], good)[5]).toBe('yes')
    expect(currentAnswer(otherDraft, { doc_title: answerTo(base, 'skip') })).toBeUndefined()
    expect(currentAnswer(base, { doc_title: answerTo(base, 'skip') })?.choice).toBe('skip')
  })

  it('an answer holds the two hashes the server sent with the word, and the text itself when the server sent none', () => {
    expect(answerTo(now, 'good')).toEqual({ choice: 'good', en: hashOf(now.english), draft: hashOf(now.draft) })
    expect(answerTo(now, 'change', 'x')).toEqual({ choice: 'change', text: 'x', en: now.english_hash, draft: now.draft_hash })
    expect(stampOf(now).en).toMatch(/^[0-9a-f]{8}$/)
    // an API older than the page sends no hash: the answer then remembers the text, and is still not carried over to another text
    const plain: Word = { id: 'doc_title', kind: 'document', english: 'Title', draft: 'Titre' }
    const answers: Answers = { doc_title: answerTo(plain, 'good') }
    expect(answers.doc_title).toEqual({ choice: 'good', en: 'Title', draft: 'Titre' })
    expect(row([plain], answers)[5]).toBe('yes')
    expect(row([{ ...plain, draft: 'Intitulé' }], answers)[5]).toBe('')
  })

  it('a row with an answer says, last in its notes cell, which text the answer was given for (the approve script checks it); a row without an answer does not', () => {
    const other = word('doc_title', 'document', 'Title', 'Titre')
    const rows = parseCsv(toCsv([now, other], { stet_no_bible: answerTo(now, 'good') }).slice(1))
    const by = (id: string): string[] => rows.find((r) => r[0] === id) ?? []
    expect(by('stet_no_bible')[4]).toBe(`${reviewerNote(now)}${NOTE_SEPARATOR}${NOTE_ANSWERED_FOR}English ${hashOf(now.english)}, draft ${hashOf(now.draft)}`)
    expect(by('stet_no_bible')[4]).toMatch(/Answered for: English [0-9a-f]{8}, draft [0-9a-f]{8}$/) // `ANSWERED_FOR` of ci/approve_labels.py
    expect(by('doc_title')[4]).toBe(reviewerNote(other))
    // Skip, and an answer for another text, leave the cell as it is with no answer
    expect(row([now], { stet_no_bible: answerTo(now, 'skip') })[4]).toBe(reviewerNote(now))
    expect(row([now], { stet_no_bible: answerTo(before, 'good') })[4]).toBe(reviewerNote(now))
    // no hash from the server: nothing a script could compare, so nothing is added
    const plain: Word = { id: 'doc_title', kind: 'document', english: 'Title', draft: 'Titre' }
    expect(row([plain], { doc_title: answerTo(plain, 'good') })[4]).toBe(reviewerNote(plain))
  })

  it('answers are kept under the key of the new shape with what they were given for; the key of the old shape is read, not written, and loses to the new one', () => {
    expect([KEY, OLD_KEY]).toEqual(['doc.review.answers.v2.', 'doc.review.answers.v1.'])
    const storage = memory({ 'doc.review.answers.v1.fr': JSON.stringify({ old_only: { choice: 'change', text: 'ancien' }, both: { choice: 'good' }, stamped_in_old: { choice: 'good', en: 'aaaaaaaa', draft: 'bbbbbbbb' } }) })
    const oldRaw = storage.data['doc.review.answers.v1.fr']
    // read: every old answer is there, without hashes (also one that claims some: the old key did not record them)
    expect(loadAnswers(storage, 'fr')).toEqual({ old_only: { choice: 'change', text: 'ancien' }, both: { choice: 'good' }, stamped_in_old: { choice: 'good' } })
    const both = word('both', 'web', 'Both', 'Les deux')
    expect(tabAnswers(() => storage, 'fr').set('both', answerTo(both, 'skip'))).toBe(true)
    expect(storage.data['doc.review.answers.v1.fr']).toBe(oldRaw) // not written
    expect(JSON.parse(storage.data['doc.review.answers.v2.fr'] ?? '{}')).toEqual({ both: { choice: 'skip', en: hashOf('Both'), draft: hashOf('Les deux') } }) // only what was answered now: the old answers are not copied over
    const loaded = loadAnswers(storage, 'fr')
    expect(loaded.both).toEqual(answerTo(both, 'skip')) // the new key wins for an id both have
    expect(loaded.old_only).toEqual({ choice: 'change', text: 'ancien' })
    expect(answerState(word('old_only', 'web', 'Old', 'Ancien'), loaded.old_only)).toBe('unchecked')
    // a stored answer with half a stamp is read as one without
    storage.setItem('doc.review.answers.v2.nl', JSON.stringify({ a: { choice: 'good', en: 'aaaaaaaa' }, b: { choice: 'good', en: 1, draft: 'bbbbbbbb' } }))
    expect(loadAnswers(storage, 'nl')).toEqual({ a: { choice: 'good' }, b: { choice: 'good' } })
    // Clear my answers removes both keys of the language, so an old answer does not come back
    expect(clearAnswers(storage, 'fr')).toBe(true)
    expect(Object.keys(storage.data)).toEqual(['doc.review.answers.v2.nl'])
    expect(loadAnswers(storage, 'fr')).toEqual({})
  })
})

// PL-2 of the second review: the spaces at the ends of a corrected text are part of it
describe('a corrected text is written exactly as the reviewer left it', () => {
  const corrected = (w: Word, text: string): string[] => (parseCsv(toCsv([w], { [w.id]: answerTo(w, 'change', text) }).slice(1))[1] ?? []).slice(5)

  it('a changed list separator keeps its space (the test of the review report)', () => {
    const w = word('common_list_separator', 'document', ', ', ', ')
    expect(corrected(w, '؛ ')).toEqual(['yes', '؛ ']) // before the fix: '؛'
    expect(corrected(w, '; ')).toEqual(['yes', '; '])
    expect(corrected(w, ' · ')).toEqual(['yes', ' · '])
    expect(corrected(w, '、')).toEqual(['yes', '、']) // a separator with no space stays without one
  })

  it('the same for every message: spaces, a no-break space and a line break at an end stay; inside the text nothing changes either', () => {
    const w = word('doc_title', 'document', 'Title', 'Titre')
    for (const text of ['Titre ', ' Titre', 'Titre\u00a0', 'Titre\n', '  Mon  titre  ']) expect(corrected(w, text), JSON.stringify(text)).toEqual(['yes', text])
  })

  it('a wording that is empty or only white space is still no answer: nothing approved, nothing written, not counted', () => {
    const w = word('common_list_separator', 'document', ', ', ', ')
    for (const text of ['', ' ', '   ', '\t', ' \n ']) {
      expect(corrected(w, text), JSON.stringify(text)).toEqual(['', ''])
      expect(progress([w], { [w.id]: answerTo(w, 'change', text) }).done).toBe(0)
    }
  })

  it('the file read back as Python\'s csv module reads it gives the same text: a field is quoted for a comma, a quote or a line break, and a space needs no quote', () => {
    const w = word('common_list_separator', 'document', ', ', ', ')
    const csv = toCsv([w], { [w.id]: answerTo(w, 'change', '؛ ') })
    expect(csv.split('\r\n')[1]?.endsWith(',yes,؛ ')).toBe(true)
    expect(toCsv([w], { [w.id]: answerTo(w, 'change', ', ') }).split('\r\n')[1]?.endsWith(',yes,", "')).toBe(true)
  })
})

// PL-3 of the second review: two tabs of one address (DOC in one, STET in another) reviewing one language
describe('two tabs on one language do not undo each other', () => {
  type Tab = { answers: TabAnswers; hears: boolean; show: () => void }
  /**
   * The storage of one address as a browser gives it to its tabs: one set of values, and a `storage` event to every OTHER open tab when a tab writes a new value or removes a key
   * (not to the tab that did it, and not when the value is the same). A tab with `hears` false gets no event (it is frozen, or kept aside): it is stale until it is shown again.
   */
  function browser(start: Record<string, string> = {}) {
    const data: Record<string, string> = { ...start }
    const tabs: Tab[] = []
    let full = false
    function open(lang = 'fr'): Tab {
      const tell = (key: string) => {
        for (const other of tabs) if (other !== tab && other.hears) other.answers.storageChanged(key)
      }
      const storage = {
        getItem: (k: string) => data[k] ?? null,
        setItem: (k: string, v: string) => {
          if (full) throw new Error('QuotaExceededError')
          if (data[k] === v) return
          data[k] = v
          tell(k)
        },
        removeItem: (k: string) => {
          if (!(k in data)) return
          delete data[k]
          tell(k)
        }
      }
      const tab: Tab = { answers: tabAnswers(() => storage, lang), hears: true, show: () => void tab.answers.storageChanged(null) }
      tabs.push(tab)
      return tab
    }
    return { data, open, fill: (on: boolean) => void (full = on), stored: (lang = 'fr') => loadAnswers({ getItem: (k: string) => data[k] ?? null, setItem: () => undefined }, lang) }
  }
  const good: Answer = { choice: 'good', en: 'aaaaaaaa', draft: 'bbbbbbbb' }
  const ids = (answers: Answers): string[] => Object.keys(answers).sort()

  it('an answer saved by another tab is still there after this tab saves (the test of the review report: both tabs were opened before either answered)', () => {
    const b = browser()
    const [tabA, tabB] = [b.open(), b.open()]
    tabA.answers.set('one', good)
    tabB.answers.set('two', good)
    expect(ids(b.stored())).toEqual(['one', 'two']) // before the fix: ['two']
    expect(ids(tabA.answers.get())).toEqual(['one', 'two'])
    expect(ids(tabB.answers.get())).toEqual(['one', 'two'])
  })

  it('twenty answers in one tab and then one in a second tab are twenty-one, in storage, in both tabs and in the file of either', () => {
    const b = browser()
    const [doc, stet] = [b.open(), b.open()]
    const words: Word[] = [...Array.from({ length: 20 }, (_, i) => word(`doc_word_${i}`, 'web', `English ${i}`, `Brouillon ${i}`)), word('stet_word', 'web', 'STET', 'STET-fr')]
    for (const w of words.slice(0, 20)) expect(doc.answers.set(w.id, answerTo(w, 'good'))).toBe(true)
    expect(ids(stet.answers.get())).toHaveLength(20) // the second tab was told of each one
    const last = words[20]
    if (!last) throw new Error('no word')
    stet.answers.set(last.id, answerTo(last, 'good'))
    expect(ids(b.stored())).toHaveLength(21)
    for (const tab of [doc, stet]) {
      expect(progress(words, tab.answers.get())).toEqual({ done: 21, total: 21 })
      expect(parseCsv(toCsv(words, tab.answers.get()).slice(1)).slice(1).map((r) => r[5])).toEqual(Array(21).fill('yes'))
    }
  })

  it('a tab that was not told (frozen, or kept aside) still does not write over the others: its answer is added to what storage holds, and it then shows all of it', () => {
    const b = browser()
    const [fresh, stale] = [b.open(), b.open()]
    stale.hears = false
    for (let i = 0; i < 20; i++) fresh.answers.set(`w${i}`, good)
    expect(ids(stale.answers.get())).toEqual([]) // it was not told: its copy is the one it opened with
    stale.answers.set('mine', good)
    expect(ids(b.stored())).toHaveLength(21)
    expect(ids(stale.answers.get())).toHaveLength(21)
    expect(ids(fresh.answers.get())).toHaveLength(21)
  })

  it('a tab that is shown again takes what storage holds now, without answering anything', () => {
    const b = browser()
    const [fresh, stale] = [b.open(), b.open()]
    stale.hears = false
    fresh.answers.set('one', good)
    expect(ids(stale.answers.get())).toEqual([])
    stale.show() // start.ts: `visibilitychange` to visible, or `pageshow` from the back and forward cache
    expect(ids(stale.answers.get())).toEqual(['one'])
  })

  it('the two tabs answer the same word: the later answer is the one kept, in both', () => {
    const b = browser()
    const [tabA, tabB] = [b.open(), b.open()]
    tabA.answers.set('w', good)
    tabB.answers.set('w', { choice: 'change', text: 'autre', en: 'aaaaaaaa', draft: 'bbbbbbbb' })
    expect(b.stored().w?.choice).toBe('change')
    expect(tabA.answers.get().w?.text).toBe('autre')
    tabA.answers.set('w', { choice: 'skip', en: 'aaaaaaaa', draft: 'bbbbbbbb' })
    expect(tabB.answers.get().w?.choice).toBe('skip')
  })

  it('Clear my answers in one tab empties the other open tab too, and what the other tab answers afterwards is kept', () => {
    const b = browser()
    const [tabA, tabB] = [b.open(), b.open()]
    tabA.answers.set('one', good)
    tabB.answers.set('two', good)
    tabA.answers.clear()
    expect(b.data).toEqual({})
    expect(tabA.answers.get()).toEqual({})
    expect(tabB.answers.get()).toEqual({}) // told by the storage event
    tabB.answers.set('three', good)
    expect(ids(b.stored())).toEqual(['three'])
    expect(ids(tabA.answers.get())).toEqual(['three'])
  })

  it('answers removed with Clear my answers do not come back from a tab that was not told: Clear wins over its older copy', () => {
    const b = browser()
    const tabA = b.open()
    tabA.answers.set('one', good)
    tabA.answers.set('two', good)
    const stale = b.open()
    stale.hears = false
    expect(ids(stale.answers.get())).toEqual(['one', 'two'])
    tabA.answers.clear()
    expect(ids(stale.answers.get())).toEqual(['one', 'two']) // still on its screen: it was not told
    stale.answers.set('three', good) // before the fix this wrote the tab's whole copy back: ['one', 'two', 'three']
    expect(ids(b.stored())).toEqual(['three'])
    expect(ids(stale.answers.get())).toEqual(['three']) // and its own screen is right from then on
    expect(ids(tabA.answers.get())).toEqual(['three'])
    // the same when the stale tab is only shown again
    const b2 = browser()
    const first = b2.open()
    first.answers.set('one', good)
    const second = b2.open()
    second.hears = false
    first.answers.clear()
    second.show()
    expect(second.answers.get()).toEqual({})
    expect(b2.data).toEqual({})
  })

  it('Clear also removes the answers of the old key for every tab, and another language or another key is not this tab\'s business', () => {
    const b = browser({ 'doc.review.answers.v1.fr': JSON.stringify({ old: { choice: 'good' } }), 'doc.review.answers.v2.nl': JSON.stringify({ n: good }) })
    const [tabA, tabB, dutch] = [b.open(), b.open(), b.open('nl')]
    expect(ids(tabB.answers.get())).toEqual(['old'])
    tabA.answers.set('new', good)
    expect(ids(tabB.answers.get())).toEqual(['new', 'old'])
    expect(ids(dutch.answers.get())).toEqual(['n'])
    tabA.answers.clear()
    expect(tabB.answers.get()).toEqual({})
    expect(ids(dutch.answers.get())).toEqual(['n']) // the other language is untouched
    expect(Object.keys(b.data)).toEqual(['doc.review.answers.v2.nl'])
    // which storage events are about this language's answers
    expect(isAnswersKey('doc.review.answers.v2.fr', 'fr')).toBe(true)
    expect(isAnswersKey('doc.review.answers.v1.fr', 'fr')).toBe(true)
    expect(isAnswersKey(null, 'fr')).toBe(true) // the whole storage was emptied
    for (const key of ['doc.review.answers.v2.nl', 'doc.review.answers.v2.frx', 'doc.review.hint.v1', 'doc.interface_language', 'unrelated']) {
      expect(isAnswersKey(key, 'fr'), key).toBe(false)
      expect(tabB.answers.storageChanged(key), key).toBe(false)
    }
    expect(tabB.answers.storageChanged('doc.review.answers.v2.fr')).toBe(true)
  })

  it('answers the browser did not keep (storage full) stay in the tab, are not lost when another tab writes, and are written with the next answer that is kept', () => {
    const b = browser()
    const [tabA, tabB] = [b.open(), b.open()]
    b.fill(true)
    expect(tabA.answers.set('unkept', good)).toBe(false)
    expect(ids(tabA.answers.get())).toEqual(['unkept'])
    expect(b.stored()).toEqual({})
    b.fill(false)
    tabB.answers.set('other', good) // tabA is told: it takes storage, and keeps what it could not save
    expect(ids(tabA.answers.get())).toEqual(['other', 'unkept'])
    expect(tabA.answers.set('next', good)).toBe(true)
    expect(ids(b.stored())).toEqual(['next', 'other', 'unkept'])
    expect(ids(tabB.answers.get())).toEqual(['next', 'other', 'unkept'])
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
    return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => void (data[k] = v), removeItem: (k: string) => void delete data[k] }
  }

  // changed: an answer is kept one at a time through the tab's own object (`tabAnswers`; the function that wrote a tab's whole copy is gone, PL-3); what is asserted is as before
  it('saves and loads answers per language, and survives a reload', () => {
    const store = memory()
    const answers: Answers = { a: { choice: 'good' }, b: { choice: 'change', text: 'x' } }
    const tab = tabAnswers(() => store, 'fr')
    expect(tab.set('a', { choice: 'good' })).toBe(true)
    expect(tab.set('b', { choice: 'change', text: 'x' })).toBe(true)
    expect(tab.get()).toEqual(answers)
    expect(loadAnswers(store, 'fr')).toEqual(answers)
    expect(tabAnswers(() => store, 'fr').get()).toEqual(answers) // a reload: the page starts again from storage
    expect(loadAnswers(store, 'nl')).toEqual({})
    expect(tabAnswers(() => store, 'nl').get()).toEqual({})
  })

  it('a damaged value, a wrong shape or blocked storage gives no answers and does not throw', () => {
    // changed: the key is `doc.review.answers.v2.<lang>`; the key of the old shape (`v1`) is read too, and a damaged value there gives no answers either
    for (const key of ['doc.review.answers.v2.fr', 'doc.review.answers.v1.fr']) {
      const store = memory()
      store.setItem(key, '{broken')
      expect(loadAnswers(store, 'fr')).toEqual({})
      store.setItem(key, '[1,2]')
      expect(loadAnswers(store, 'fr')).toEqual({})
      store.setItem(key, JSON.stringify({ a: { choice: 'maybe' }, b: 3, c: { choice: 'skip' } }))
      expect(loadAnswers(store, 'fr')).toEqual({ c: { choice: 'skip' } })
    }
    const blocked = { getItem: () => { throw new Error('blocked') }, setItem: () => { throw new Error('blocked') }, removeItem: () => { throw new Error('blocked') } }
    expect(loadAnswers(blocked, 'fr')).toEqual({})
    // changed: asked of the tab's object; a blocked or absent storage still answers false ("not kept"), and the tab holds the answer until the page closes
    for (const storage of [blocked, null, undefined]) {
      const tab = tabAnswers(() => storage, 'fr')
      expect(tab.get()).toEqual({})
      expect(tab.set('a', { choice: 'good' })).toBe(false)
      expect(tab.get()).toEqual({ a: { choice: 'good' } })
      expect(() => tab.clear()).not.toThrow()
      expect(tab.get()).toEqual({})
    }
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

  // changed from "the answers file is unchanged by the descriptions" (the notes cell was empty): the row is the same in every column except the notes cell, which now holds the place and the description
  it('the separator row carries its own where-text, text and draft as before, and the place and the description in the notes cell', () => {
    const w: Word = { id: 'common_list_separator', kind: 'document', english: ', ', draft: '، ' }
    const rows = parseCsv(toCsv([w], {}).slice(1))
    expect(rows[1]).toEqual([
      'common_list_separator',
      'Document words (printed in the Word file and the PDF)',
      ', ',
      '، ',
      'Where it appears: Between the items of a list: the resources and the books on the title page, and the chapters in the Translation Words "Used in" lines. | What it is: Punctuation placed between items in a list.',
      '',
      ''
    ])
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

describe('Clear my answers', () => {
  function memory(extra: Record<string, string> = {}) {
    const data: Record<string, string> = { ...extra }
    return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => void (data[k] = v), removeItem: (k: string) => void delete data[k] }
  }

  // changed: the key of a language is `doc.review.answers.v2.<lang>` (it was `v1`); what is asserted is the same, for the new key, and the old key of another language stays as well
  it('removes the key of the language under review and nothing else: other languages, the page\'s own choice, the hint and unrelated storage stay', () => {
    const store = memory({ 'doc.interface_language': 'fr', 'unrelated.key': 'keep me', 'doc.review.answers.v2.frx': '{"a":{"choice":"good"}}', 'doc.review.answers.v1.frx': '{"a":{"choice":"good"}}', 'doc.review.answers.v1.nl': '{"z":{"choice":"good"}}' })
    const fr = tabAnswers(() => store, 'fr')
    fr.set('a', { choice: 'good' })
    fr.set('b', { choice: 'change', text: 'x' })
    tabAnswers(() => store, 'nl').set('c', { choice: 'skip' })
    tabAnswers(() => store, 'arb').set('d', { choice: 'good' })
    markHintSeen(store)
    const before = { ...store.data }
    expect(clearAnswers(store, 'fr')).toBe(true)
    expect(Object.keys(before)).toContain('doc.review.answers.v2.fr')
    expect(Object.keys(store.data).sort()).toEqual(Object.keys(before).filter((k) => k !== 'doc.review.answers.v2.fr').sort())
    for (const [k, v] of Object.entries(before)) if (k !== 'doc.review.answers.v2.fr') expect(store.data[k], k).toBe(v)
    expect(loadAnswers(store, 'fr')).toEqual({})
    expect(loadAnswers(store, 'nl')).toEqual({ z: { choice: 'good' }, c: { choice: 'skip' } })
    expect(loadAnswers(store, 'arb')).toEqual({ d: { choice: 'good' } })
    expect(hintSeen(store)).toBe(true) // the hint's key is not an answer: it is not removed
    expect(store.data['unrelated.key']).toBe('keep me')
    for (const k of ['doc.review.answers.v2.frx', 'doc.review.answers.v1.frx']) expect(store.data[k]).toBe('{"a":{"choice":"good"}}') // a language whose code starts like this one is not touched
  })

  it('clearing a language with no answers, blocked storage or no storage does not throw', () => {
    const store = memory({ other: '1' })
    expect(clearAnswers(store, 'fr')).toBe(true)
    expect(store.data).toEqual({ other: '1' })
    expect(clearAnswers({ removeItem: () => { throw new Error('blocked') } }, 'fr')).toBe(false)
    expect(clearAnswers(null, 'fr')).toBe(false)
    expect(clearAnswers(undefined, 'fr')).toBe(false)
  })

  it('the hint of the answer mode switch is remembered under its own key, which is not an answers key', () => {
    const store = memory()
    expect(hintSeen(store)).toBe(false)
    expect(markHintSeen(store)).toBe(true)
    expect(hintSeen(store)).toBe(true)
    expect(Object.keys(store.data)).toEqual([HINT_KEY])
    expect(HINT_KEY.startsWith('doc.review.answers.')).toBe(false)
    expect(hintSeen(null)).toBe(false)
    expect(markHintSeen(null)).toBe(false)
    expect(hintSeen({ getItem: () => { throw new Error('blocked') } })).toBe(false)
  })

  it('the strings of the confirmation say what is removed, that it cannot be undone, and that downloaded files are not changed, in plain words (not "never")', () => {
    expect(EN.review_clear).toBe('Clear my answers')
    expect(EN.review_clear_body).toContain('removes every answer')
    expect(EN.review_clear_body).toContain('cannot be undone')
    expect(EN.review_clear_body).toContain('downloaded are not changed')
    for (const id of ['review_clear', 'review_clear_title', 'review_clear_body', 'review_clear_confirm', 'review_clear_cancel', 'review_pick_on', 'review_pick_off', 'review_pick_hint', 'review_pick_hint_close'] as const) expect(EN[id].toLowerCase(), id).not.toMatch(/\bnever\b/)
    expect(EN.review_pick_on).toBe("Answer mode: on. Turn off to use the page's own buttons")
    expect(EN.review_pick_off).toBe('Answer mode: off. Turn on to click words and answer')
  })
})

describe('which numbers a plural line is used for, and the line with an example number', () => {
  const view = (lang: string, area = 'common') => pluralView(readJson(`web/${area}/draft/${lang}.json`).common_findings_note ?? '')

  it('English: one is 1, other is 2 and every larger number; a line for =0 takes 0 out of the others', () => {
    const en = pluralNumbers('en')
    expect(en?.get('one')).toEqual({ label: '1', sample: 1 })
    expect(en?.get('other')).toEqual({ label: '0, 2 and every larger number', sample: 2 })
    const exact = pluralNumbers('en', [0])
    expect(exact?.get('other')).toEqual({ label: '2 and every larger number', sample: 2 })
  })

  it('French: one covers 0 and 1, other is 2 to 999,999 and every other number, and many (whole millions) is found when the browser has it', () => {
    const fr = pluralNumbers('fr')
    expect(fr?.get('one')).toEqual({ label: '0, 1', sample: 1 })
    expect(fr?.get('other')).toEqual({ label: '2 to 999,999 and every other number', sample: 2 })
    // the browser's rules decide whether French has `many` (newer data: whole millions); the expectation follows the same rules
    const hasMany = new Intl.PluralRules('fr').select(1_000_000) === 'many'
    expect(fr?.has('many')).toBe(hasMany)
    if (hasMany) {
      expect(fr?.get('many')?.label).toMatch(/^1,000,000, 2,000,000 and so on$/)
      expect(fr?.get('many')?.sample).toBe(1_000_000)
    }
  })

  it('Arabic: zero, one, two, few, many and other, each with the numbers its rule picks', () => {
    for (const code of ['ar', 'arb']) {
      const ar = pluralNumbers(code)
      expect([...(ar?.keys() ?? [])].sort()).toEqual(['few', 'many', 'one', 'other', 'two', 'zero'])
      expect(ar?.get('zero')).toEqual({ label: '0', sample: 0 })
      expect(ar?.get('one')).toEqual({ label: '1', sample: 1 })
      expect(ar?.get('two')).toEqual({ label: '2', sample: 2 })
      expect(ar?.get('few')).toEqual({ label: '3 to 10, 103 to 110, 203 to 210 and so on', sample: 3 })
      expect(ar?.get('many')).toEqual({ label: '11 to 99, 111 to 199, 211 to 299 and so on', sample: 11 })
      expect(ar?.get('other')).toEqual({ label: '100 to 102, 200 to 202, 300 to 302 and every other number', sample: 100 })
    }
  })

  it('Urdu: one is 1, other is 0, then 2 and every larger number', () => {
    const ur = pluralNumbers('ur')
    expect(ur?.get('one')).toEqual({ label: '1', sample: 1 })
    expect(ur?.get('other')).toEqual({ label: '0, 2 and every larger number', sample: 2 })
    expect([...(ur?.keys() ?? [])].sort()).toEqual(['one', 'other'])
  })

  it('a form only numbers with a fraction use (Russian other) says so; a language the browser has no rules for gives null (the generic labels stay)', () => {
    const ru = pluralNumbers('ru')
    expect(ru?.get('other')).toEqual({ label: 'numbers with a fraction, such as 1.5', sample: 1.5 })
    expect(pluralNumbers('ayt')).toBeNull()
    expect(pluralNumbers('not a tag!')).toBeNull()
    expect(pluralRulesOf('ayt')).toBeNull()
    expect(pluralRulesOf('fr')).not.toBeNull()
  })

  it('is computed from the rules, not written per language: for every language of the catalog, each form\'s example number is picked by that form\'s rule, and every form the rules use for 0 to 1,000 is there', () => {
    const langs = readdirSync(resolve(catalog, 'web/common/draft')).filter((f) => f.endsWith('.json') && !f.endsWith('.states.json')).map((f) => f.replace('.json', ''))
    expect(langs.length).toBeGreaterThan(20)
    let known = 0
    for (const lang of langs) {
      const rules = pluralRulesOf(lang)
      const found = pluralNumbers(lang)
      expect(found === null, lang).toBe(rules === null)
      if (!rules || !found) continue
      known++
      for (const [cat, info] of found) {
        if (Number.isInteger(info.sample)) expect(rules.select(info.sample), `${lang} ${cat}`).toBe(cat)
        expect(info.label.length, `${lang} ${cat}`).toBeGreaterThan(0)
      }
      const used = new Set<string>()
      for (let n = 0; n <= 1000; n++) used.add(rules.select(n))
      for (const cat of used) expect(found.has(cat), `${lang} ${cat}`).toBe(true)
    }
    expect(known).toBeGreaterThan(20)
  })

  it('the filled-in lines: French common_findings_note read with real numbers, the stored text untouched', () => {
    const v = view('fr')
    if (!v) throw new Error('no French plural')
    const fr = pluralNumbers('fr')
    const line = (cat: string) => {
      const f = v.forms.find((x) => x.category === cat)
      const n = fr?.get(cat)?.sample
      if (!f || n === undefined) throw new Error(`no ${cat}`)
      return fillNumber(v, f, 'fr', n)
    }
    expect(line('one')).toBe('1 note concernant ce document')
    expect(line('other')).toBe('2 notes concernant ce document')
    if (fr?.has('many')) expect(line('many').replace(/\s/g, ' ')).toBe('1 000 000 notes concernant ce document')
    // the stored text still has the # (the file keeps the raw text)
    expect(v.forms.map((f) => f.text)).toEqual(['# note concernant ce document', '# notes concernant ce document', '# notes concernant ce document'])
  })

  it('the filled-in lines: English, Arabic and Urdu, one line per form, every # put in place and every other piece left as written', () => {
    const en = pluralView(readJson('web/common/en.json').common_findings_note ?? '')
    if (!en) throw new Error('no English plural')
    const numbersEn = pluralNumbers('en')
    expect(en.forms.map((f) => fillNumber(en, f, 'en', numbersEn?.get(f.category)?.sample ?? -1))).toEqual(['1 note about this document', '2 notes about this document'])
    for (const [lang, forms] of [['arb', 6], ['ur', 2]] as const) {
      const v = view(lang)
      const numbers = pluralNumbers(lang)
      expect(v?.forms).toHaveLength(forms)
      for (const f of v?.forms ?? []) {
        const n = numbers?.get(f.category)?.sample
        if (n === undefined || !v) throw new Error(`${lang} ${f.category}`)
        const filled = fillNumber(v, f, lang, n)
        expect(filled, `${lang} ${f.category}`).not.toContain('#')
        expect(filled, `${lang} ${f.category}`).toBe(f.text.split('#').join(numberIn(lang, n)))
      }
    }
    // pieces other than the number are not touched, and a # outside the plural is not the number
    const mixed = pluralView('{lang} has {count, plural, one {# book} other {# books}} (# of them {x})')
    if (!mixed) throw new Error('no view')
    expect(fillNumber(mixed, mixed.forms[1] ?? mixed.forms[0]!, 'en', 5)).toBe('{lang} has 5 books (# of them {x})')
    expect(numberIn('fr', 1_000_000).replace(/\D/g, '')).toBe('1000000')
    expect(numberIn('ayt', 1234)).toBe('1,234')
  })
})
