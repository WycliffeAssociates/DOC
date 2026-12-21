// The book names in the four "Add OT Survey" checkboxes of the Passages page (the fix is change 6f391932, the report of that fix).
//
// The names come from the FIRST language chosen in step 1, not from the interface language: `AddOTComponent.svelte` reads `bookCodesAndNamesLang0`, the list the page itself fetched from
// `GET /book_codes_for_lang_from_usfm_only/<lang0>`. The unit tests (`otSurveyNames.test.ts`) and the Rust route test (`doc-shell/tests/book_names.rs`) prove the pieces; this file runs the real
// page against the real stack and shows what a reader sees.
//
// What the cases assert, and where the expectation comes from:
//   * The page's OWN answer for the chosen language is captured (the response of the book-list request the page makes) and the label must show the names in it for the eight books that
//     end the four ranges (gen deu / jos est / job sng / isa mal): the name the list gives, the English name where the list gives none. That is the rule of the product, applied to the data of
//     the day, so the test does not break when the catalog of the day changes a name. Every case also logs the real values (`OTLABELS ...`) so the CI log is the evidence.
//   * Cases that must not be a tautology also carry a fixed fact: es-419 has Spanish names that differ from the English ones (Genesis is not "Genesis" in the label), English chosen stays
//     plain English, whatever the interface language is.
//   * pmy and ur are recorded as the stack really behaves (the language's own list, else kitchen's names, else English: `fallback_name` in `doc-lookup/src/booklist.rs`). If the stack has no
//     names for them the labels are English and the test says so in its annotation; it does not pretend otherwise. If the stack shows no OT checkbox at all for a language (no OT survey
//     passages for it) the test is skipped with that reason, since there is no label to read.
//   * The interface language is changed with the picker, which exists when the approval switch is `draft` (the job starts the stack that way): the case "interface French, es-419 chosen"
//     proves the chosen language, not the interface, picks the names.
import { expect, test } from '@playwright/test'
import type { Page } from '@playwright/test'
import { skipUnlessAvailable } from './real_data'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const PASSAGES_LANGUAGE = `${UI}/passages/language`

/** The English names of the eight books that end the four ranges (the page's own English table, `bible-books.ts`; "Song of Songs" is what the label shows, see passages_test_2.ts). */
const ENGLISH: Record<string, string> = {
  gen: 'Genesis',
  deu: 'Deuteronomy',
  jos: 'Joshua',
  est: 'Esther',
  job: 'Job',
  sng: 'Song of Songs',
  isa: 'Isaiah',
  mal: 'Malachi'
}
const RANGES: [string, string, string][] = [
  ['rg1', 'gen', 'deu'],
  ['rg2', 'jos', 'est'],
  ['rg3', 'job', 'sng'],
  ['rg4', 'isa', 'mal']
]

// the direction isolates the page puts around a name that is not the English one
const isolates = (s: string) => s.replace(/[⁦-⁩]/g, '')

const picker = (page: Page, label = 'Interface language') => page.getByRole('combobox', { name: label })

/** Choose the interface language the way a reader does (the picker exists when the approval switch is `draft`). */
async function chooseInterface(page: Page, query: string, name: string, label = 'Interface language') {
  const box = picker(page, label)
  await expect(box).toBeVisible({ timeout: 90_000 })
  await box.click()
  await box.fill(query)
  await page.getByRole('option', { name }).click()
}

/** Tick a language on the language step by its code ("Name (code)"), on whichever tab (gateway or heart) lists it. */
async function chooseLanguage(page: Page, code: string) {
  const box = page.getByRole('checkbox', { name: new RegExp(`\\(${code}\\)$`) })
  if ((await box.count()) === 0) {
    for (const tab of ['Heart', 'Gateway']) {
      const button = page.getByRole('button', { name: tab, exact: false }).first()
      if ((await button.count()) > 0) await button.click()
      if ((await box.count()) > 0) break
    }
  }
  await box.first().check()
}

type Names = [string, string][]
type Seen = { names: Record<string, Names>; labels: Record<string, string>; text: string }

/**
 * Open the language step, optionally set the interface language first, choose the languages, go to the step with the OT checkboxes and read the four labels.
 * `names` holds, for each chosen language, the list the page itself received from the book-list route.
 */
async function openOtLabels(page: Page, chosen: string[], interfaceChoice?: { query: string; name: string }): Promise<Seen | null> {
  const names: Record<string, Names> = {}
  page.on('response', async (response) => {
    const match = /\/book_codes_for_lang_from_usfm_only\/([^/?]+)$/.exec(response.url().split('?')[0])
    if (match && response.ok()) names[decodeURIComponent(match[1])] = (await response.json()) as Names
  })
  await page.goto(PASSAGES_LANGUAGE)
  if (interfaceChoice) await chooseInterface(page, interfaceChoice.query, interfaceChoice.name)
  await expect(page.getByRole('checkbox').first()).toBeVisible({ timeout: 90_000 })
  for (const code of chosen) await chooseLanguage(page, code)
  await page.locator('button.next-button:visible').click()
  await page.waitForURL('**/passages/passages', { timeout: 90_000 })
  const first = page.locator('#add-ot-rg1-passages')
  try {
    await expect(first).toBeVisible({ timeout: 90_000 })
  } catch {
    return null // the stack shows no OT checkbox for this choice
  }
  const labels: Record<string, string> = {}
  for (const [group] of RANGES) {
    const row = page.locator(`#add-ot-${group}-passages`)
    // the rows appear one by one as the page reads each group's passages: wait for each, and record only the ones the stack really shows
    await row.waitFor({ state: 'visible', timeout: 60_000 }).catch(() => undefined)
    if ((await row.count()) > 0) labels[group] = ((await row.locator('label').innerText()) ?? '').trim()
  }
  const text = await page.locator('body').innerText()
  return { names, labels, text }
}

/** The name the label shows for a book: the chosen language's list (a non-empty name), else English. */
function expectedName(list: Names | undefined, code: string): string {
  return (list ?? []).find(([c]) => c === code)?.[1]?.trim() || ENGLISH[code]
}

function log(what: string, seen: Seen, lang: string) {
  const own = RANGES.flatMap(([, a, b]) => [a, b]).map((code) => `${code}=${expectedName(seen.names[lang], code)}`)
  console.log(`OTLABELS ${what}: list for ${lang} has ${seen.names[lang]?.length ?? 0} books; names ${own.join(' ')}; labels ${JSON.stringify(seen.labels)}`)
}

/** Every label shows the names (with the language's list, else English) of its two books, in that order, and the first range label is the one that carries gen and deu. */
function expectLabelsShow(seen: Seen, lang: string, what: string) {
  for (const [group, from, to] of RANGES) {
    const label = seen.labels[group]
    if (label === undefined) continue // the stack offers no checkbox for this range
    const plain = isolates(label)
    const a = expectedName(seen.names[lang], from)
    const b = expectedName(seen.names[lang], to)
    expect(plain, `${what}: ${group} shows ${a}`).toContain(a)
    expect(plain, `${what}: ${group} shows ${b}`).toContain(b)
    expect(plain.indexOf(a), `${what}: ${group} has ${a} before ${b}`).toBeLessThan(plain.lastIndexOf(b))
  }
}

test.use({ viewport: { width: 1200, height: 800 }, locale: 'en-US' })

test.describe('the OT survey checkboxes name the books in the language chosen in step 1', () => {
  test('English chosen, English interface: plain English names (regression guard)', async ({ page }) => {
    test.setTimeout(300_000)
    const seen = await openOtLabels(page, ['en'])
    expect(seen, 'English has OT survey checkboxes').not.toBeNull()
    log('en chosen, interface en', seen!, 'en')
    expect(Object.keys(seen!.labels), 'the stack shows all four OT checkboxes').toEqual(['rg1', 'rg2', 'rg3', 'rg4'])
    expect(seen!.labels.rg1).toBe('Add OT Survey RG1 Passages only (Genesis to Deuteronomy)')
    expect(seen!.labels.rg2).toBe('Add OT Survey RG2 Passages only (Joshua to Esther)')
    expect(seen!.labels.rg3).toBe('Add OT Survey RG3 Passages only (Job to Song of Songs)')
    expect(seen!.labels.rg4).toBe('Add OT Survey RG4 Passages only (Isaiah to Malachi)')
    expect(/[⁦-⁩]/.test(seen!.text.split('Add OT Survey RG1')[1]?.slice(0, 80) ?? '')).toBe(false) // no isolate around a plain English name
  })

  test('es-419 chosen, English interface: Spanish book names, English words', async ({ page }) => {
    test.setTimeout(300_000)
    const seen = await openOtLabels(page, ['es-419'])
    expect(seen, 'es-419 has OT survey checkboxes').not.toBeNull()
    log('es-419 chosen, interface en', seen!, 'es-419')
    expect(Object.keys(seen!.labels), 'the stack shows all four OT checkboxes').toEqual(['rg1', 'rg2', 'rg3', 'rg4'])
    const list = seen!.names['es-419']
    expect(list?.length ?? 0, 'the page got a book list for es-419').toBeGreaterThan(0)
    // a fixed fact, not derived: Spanish names are not the English ones (Job is the same word in both, so it is not asserted either way)
    expect(expectedName(list, 'gen')).not.toBe('Genesis')
    expect(isolates(seen!.labels.rg1)).not.toContain('Genesis ')
    expect(isolates(seen!.labels.rg1)).toContain('Deuteronomio')
    expect(isolates(seen!.labels.rg1)).toMatch(/^Add OT Survey RG1 Passages only \(/) // the words are the interface's (English)
    expectLabelsShow(seen!, 'es-419', 'es-419 chosen, English interface')
  })

  test('es-419 chosen, French interface: still the Spanish names (the chosen language drives the names, the interface drives the words)', async ({ page }) => {
    test.setTimeout(300_000)
    const seen = await openOtLabels(page, ['es-419'], { query: 'fra', name: 'Français' })
    expect(seen, 'es-419 has OT survey checkboxes').not.toBeNull()
    log('es-419 chosen, interface fr', seen!, 'es-419')
    expect(Object.keys(seen!.labels), 'the stack shows all four OT checkboxes').toEqual(['rg1', 'rg2', 'rg3', 'rg4'])
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr') // the interface really is French
    expect(isolates(seen!.labels.rg1)).not.toMatch(/^Add OT Survey/) // and the words are not English
    expect(isolates(seen!.labels.rg1)).toContain('Deuteronomio')
    expect(isolates(seen!.labels.rg1)).not.toContain('Deuteronomy')
    expectLabelsShow(seen!, 'es-419', 'es-419 chosen, French interface')
  })

  test('English chosen, French interface: English names inside the French words (the interface does not translate the names)', async ({ page }) => {
    test.setTimeout(300_000)
    const seen = await openOtLabels(page, ['en'], { query: 'fra', name: 'Français' })
    expect(seen, 'English has OT survey checkboxes').not.toBeNull()
    log('en chosen, interface fr', seen!, 'en')
    expect(Object.keys(seen!.labels), 'the stack shows all four OT checkboxes').toEqual(['rg1', 'rg2', 'rg3', 'rg4'])
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr')
    expect(isolates(seen!.labels.rg1)).toContain('Genesis')
    expect(isolates(seen!.labels.rg1)).toContain('Deuteronomy')
    expect(isolates(seen!.labels.rg3)).toContain('Song of Songs')
    expectLabelsShow(seen!, 'en', 'en chosen, French interface')
  })

  // pmy has no Bible and no list of its own: the route lists the books of its notes and names each one kitchen's national name, else the English name. This test records what the stack
  // really returns (the names the page received are logged) and asserts the label equals them. What CI's data returned (run 49448457457): a list of 66 books whose names are ALL English
  // (kitchen has no pmy names in CI's data), so the labels are plain English; the expectation is derived from the page's own list, so a catalog that gains pmy names changes the log, not the verdict.
  test('pmy chosen, English interface: the names the stack returns for pmy (kitchen\'s, else English)', async ({ page }) => {
    test.setTimeout(300_000)
    const seen = await openOtLabels(page, ['pmy'])
    skipUnlessAvailable(seen !== null, 'the stack shows no OT survey checkbox for pmy: no label to read')
    log('pmy chosen, interface en', seen!, 'pmy')
    const english = RANGES.every(([, a, b]) => expectedName(seen!.names['pmy'], a) === ENGLISH[a] && expectedName(seen!.names['pmy'], b) === ENGLISH[b])
    test.info().annotations.push({ type: 'pmy names', description: english ? 'English: the stack has no names for pmy' : "kitchen's (or the language's own) names" })
    expectLabelsShow(seen!, 'pmy', 'pmy chosen, English interface')
  })

  // ur: this records CURRENT behaviour, not a promise about Urdu. What CI returned (run 49448457457): a list of 27 books with English names only, so English labels. The rule today is: the language's own list, then kitchen's names, else English (no Urdu name source of its own exists,
  // see the report on the Urdu book-name source). A change to that rule changes this test's logged values, not its assertion (the label equals what the page's list says).
  test('ur chosen, English interface: records the current rule (own list, then kitchen, else English)', async ({ page }) => {
    test.setTimeout(300_000)
    const seen = await openOtLabels(page, ['ur'])
    skipUnlessAvailable(seen !== null, 'the stack shows no OT survey checkbox for ur: no label to read')
    log('ur chosen, interface en', seen!, 'ur')
    const english = RANGES.every(([, a, b]) => expectedName(seen!.names['ur'], a) === ENGLISH[a] && expectedName(seen!.names['ur'], b) === ENGLISH[b])
    test.info().annotations.push({ type: 'ur names', description: english ? 'English: the stack has no names for ur' : "own list or kitchen's names" })
    expectLabelsShow(seen!, 'ur', 'ur chosen, English interface')
  })

  test('two languages chosen (es-419 first, English second): the first one names the books', async ({ page }) => {
    test.setTimeout(300_000)
    const seen = await openOtLabels(page, ['es-419', 'en'])
    expect(seen, 'es-419 and en have OT survey checkboxes').not.toBeNull()
    log('es-419 then en chosen, interface en', seen!, 'es-419')
    expect(Object.keys(seen!.labels), 'the stack shows all four OT checkboxes').toEqual(['rg1', 'rg2', 'rg3', 'rg4'])
    expect(isolates(seen!.labels.rg1)).toContain('Deuteronomio')
    expectLabelsShow(seen!, 'es-419', 'es-419 then en chosen')
  })
})
