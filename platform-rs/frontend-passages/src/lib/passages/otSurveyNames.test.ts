// The book names of the four "Add OT Survey" buttons: the messages hold `{from}` and `{to}`, the drafts hold no book name, the page fills the placeholders with the names the
// page's language has in the book list (kitchen's, through the route the page already reads) and with the English name where it has none (docs/L10N.md).
import { describe, expect, it, vi } from 'vitest'
import { translator, type Catalog } from '$kit/l10n/messages'
import passages from '../../../../crates/doc-l10n/catalog/web/passages/en.json'
import esDraft from '../../../../crates/doc-l10n/catalog/web/passages/draft/es-419.json'
import pmyDraft from '../../../../crates/doc-l10n/catalog/web/passages/draft/pmy.json'
import arbDraft from '../../../../crates/doc-l10n/catalog/web/passages/draft/arb.json'
import { booksMap } from '../bible-books'
import addOtComponent from '../../routes/passages/passages/AddOTComponent.svelte?raw'
import {
  OT_SURVEY_RANGES,
  bookName,
  fetchBookNames,
  isEnglish,
  otSurveyRangeNames
} from './otSurveyNames'

const IDS = ['passages_add_ot_rg1', 'passages_add_ot_rg2', 'passages_add_ot_rg3', 'passages_add_ot_rg4'] as const
const FSI = '⁨'
const PDI = '⁩'

// what the route answers for es-419: the language's own names of the books it has
const ES: [string, string][] = [
  ['gen', 'Génesis'],
  ['deu', 'Deuteronomio'],
  ['jos', 'Josué'],
  ['est', 'Ester'],
  ['job', 'Job'],
  ['sng', 'Cantares'],
  ['isa', 'Isaías'],
  ['mal', 'Malaquías']
]

function label(id: (typeof IDS)[number], language: string, served: Catalog | null, names: [string, string][]) {
  const t = translator(passages as Record<string, string>, served, language)
  const group = ('rg' + id.slice(-1)) as keyof typeof OT_SURVEY_RANGES
  const range = otSurveyRangeNames(names, language)[group]
  return t(id, { from: range.from, to: range.to })
}

describe('the four labels', () => {
  it('are the English text of before in English', () => {
    expect(IDS.map((id) => label(id, 'en', null, []))).toEqual([
      'Add OT Survey RG1 Passages only (Genesis to Deuteronomy)',
      'Add OT Survey RG2 Passages only (Joshua to Esther)',
      'Add OT Survey RG3 Passages only (Job to Song of Songs)',
      'Add OT Survey RG4 Passages only (Isaiah to Malachi)'
    ])
  })

  it('take the names of a language that has them (es-419: the draft words around the names of the list)', () => {
    const labels = IDS.map((id) => label(id, 'es-419', esDraft, ES))
    expect(labels[0]).toBe(
      `Agregar solo los pasajes RG1 del Antiguo Testamento (de ${FSI}Génesis${PDI} a ${FSI}Deuteronomio${PDI})`
    )
    expect(labels[2]).toContain(`${FSI}Cantares${PDI})`)
    expect(labels[3]).toContain(`${FSI}Isaías${PDI}`)
  })

  it('take the English names where the language has no list (pmy: the draft words, the English names)', () => {
    const labels = IDS.map((id) => label(id, 'pmy', pmyDraft, []))
    expect(labels[0]).toBe(`Tambah bagian RG1 survei Perjanjian Lama saja (${FSI}Genesis${PDI} sampai ${FSI}Deuteronomy${PDI})`)
    expect(labels[2]).toContain(`${FSI}Song of Songs${PDI})`)
  })

  it('take a name from the list and the English name for a book the list lacks', () => {
    const partial: [string, string][] = [['gen', 'Génesis']]
    expect(bookName('gen', partial)).toBe('Génesis')
    expect(bookName('deu', partial)).toBe('Deuteronomy')
    expect(bookName('sng', [['sng', '  ']])).toBe('Song of Songs')
    expect(bookName('zzz', [])).toBe('zzz')
  })

  it('keep a right-to-left sentence whole around English names (arb with no list)', () => {
    const text = label('passages_add_ot_rg1', 'arb', arbDraft, [])
    expect(text).toBe(`إضافة مقاطع RG1 فقط من مسح العهد القديم (من ${FSI}Genesis${PDI} إلى ${FSI}Deuteronomy${PDI})`)
  })

  it('stay English, with the English words, in a language with no draft', () => {
    expect(label('passages_add_ot_rg2', 'xx', null, [])).toBe(
      `Add OT Survey RG2 Passages only (${FSI}Joshua${PDI} to ${FSI}Esther${PDI})`
    )
  })
})

describe('the ranges and the English names', () => {
  it('are the ranges of the buttons: gen to deu, jos to est, job to sng, isa to mal', () => {
    expect(OT_SURVEY_RANGES).toEqual({
      rg1: { from: 'gen', to: 'deu' },
      rg2: { from: 'jos', to: 'est' },
      rg3: { from: 'job', to: 'sng' },
      rg4: { from: 'isa', to: 'mal' }
    })
    expect(booksMap['sng']).toBe('Song of Songs')
  })

  it('tell English from another language', () => {
    expect(['en', 'en-GB', 'EN'].every(isEnglish)).toBe(true)
    expect(['es-419', 'arb', 'ur', 'fr'].some(isEnglish)).toBe(false)
  })

  it('no draft message of the four holds a name of the English table', () => {
    // the strict check is in Rust (crates/doc-canon/tests/web_book_names.rs, every language of kitchen); this one is for the page's own English table
    for (const draft of [esDraft, pmyDraft, arbDraft] as Record<string, string>[]) {
      for (const id of IDS) {
        for (const name of Object.values(booksMap)) {
          expect(draft[id]).not.toContain(name)
        }
        expect(draft[id]).toContain('{from}')
        expect(draft[id]).toContain('{to}')
      }
    }
  })
})

describe('the book list of the page language', () => {
  it('is read from the route the page already uses, for the page language', async () => {
    const fetchFn = vi.fn(async () => new Response(JSON.stringify(ES), { status: 200 })) as unknown as typeof fetch
    const names = await fetchBookNames('es-419', 'http://api', '/book_codes_for_lang_from_usfm_only/', fetchFn)
    expect(fetchFn).toHaveBeenCalledWith('http://api/book_codes_for_lang_from_usfm_only/es-419')
    expect(names).toEqual(ES)
  })

  it('is empty for an answer that is not a list, and an error for a failure (the labels then show English)', async () => {
    const odd = vi.fn(async () => new Response('{"detail":"x"}', { status: 200 })) as unknown as typeof fetch
    expect(await fetchBookNames('xx', 'http://api', '/b/', odd)).toEqual([])
    const bad = vi.fn(async () => new Response('no', { status: 422, statusText: 'Unprocessable' })) as unknown as typeof fetch
    await expect(fetchBookNames('xx', 'http://api', '/b/', bad)).rejects.toThrow('Unprocessable')
  })
})

describe('the component', () => {
  it('asks the message for the names and keeps the names out of the catalog', () => {
    for (const id of IDS) {
      expect(addOtComponent).toContain(`$t('${id}', {`)
      expect(addOtComponent).not.toContain(`$t('${id}')`)
    }
    expect(addOtComponent).toContain('otSurveyRangeNames')
    expect(addOtComponent).toContain('PUBLIC_BOOK_CODES_FROM_USFM_ONLY_URL')
  })
})
