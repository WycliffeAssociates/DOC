// DOC's wizard with Gujarati, on the real stack and the real data of the day: no stub, no fake (added scope).
//
// gu is the language of the live catalog that has books with a repository and no chapters (Nahum, Lamentations, Ezekiel and Daniel were recorded 2026-12-13: 41 books listed, 37 with
// text). The stubbed tests of step 2 (`step2_books_web_test.ts`) and step 3 (`offer_list_web_test.ts`) stay; these two drive the real UI and let the data be what it is:
//   1. gu alone: step 2 lists exactly the books the stack lists for gu with text (the page's own request `GET /book_codes_for_lang/gu?with_text=true`), and not one of the four
//      books with no text. The real count is logged (`GUSTEP2 ...`).
//   2. gu plus English: a book gu lacks and English has (Lamentations, else Ezekiel, else Daniel) is chosen, Next, and step 3 shows English's resource types (the ones the stack
//      answers for en and these books) while the wait message ("Acquiring and analyzing resources") goes away. The real answers for en and gu are logged.
// If the real UI does not offer Gujarati in the lane's data the tests are skipped with that reason on a developer's machine and fail in CI (`real_data.ts`); nothing is faked.
import { expect, test } from '@playwright/test'
import type { Page } from '@playwright/test'
import { skipUnlessAvailable } from './real_data'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const LANGUAGES = `${UI}/languages`
const NO_TEXT = ['nam', 'lam', 'ezk', 'dan']

test.use({ viewport: { width: 1200, height: 800 }, locale: 'en-US' })

/** The Gujarati row of the language list (gateway or heart tab), by its English name; false when the real UI does not offer it. A tab's list renders after the click, so each tab
 * is waited on (up to 5 s) before Gujarati is declared not offered: a count taken at once reads the list as it was before the click and says "not offered" for a language that is. */
async function chooseGujarati(page: Page): Promise<boolean> {
  await page.goto(LANGUAGES)
  await expect(page.getByText('English').first()).toBeVisible({ timeout: 90_000 })
  const gu = page.getByText(/\(Gujarati\)/).first()
  for (const tab of [null, 'Heart', 'Gateway']) {
    if (tab) {
      const button = page.getByRole('button', { name: tab }).first()
      if ((await button.count()) > 0) await button.click()
    }
    if (await gu.waitFor({ state: 'visible', timeout: 5_000 }).then(() => true, () => false)) {
      await gu.click()
      return true
    }
  }
  return false
}

async function chooseEnglish(page: Page) {
  const heart = page.getByRole('button', { name: 'Gateway' }).first()
  if ((await page.getByText('English').first().count()) === 0 && (await heart.count()) > 0) await heart.click()
  await page.getByText('English').first().click()
}

/** The books page shows the Old Testament behind a tab: open it when there is one. */
async function showOldTestament(page: Page) {
  const ot = page.getByRole('button', { name: /^Old Testament$/ }).first()
  if ((await ot.count()) > 0) await ot.click()
}

const bookBox = (page: Page, code: string) => page.getByRole('checkbox', { name: new RegExp(` ${code}$`) })

test('gu alone: step 2 lists the books gu has text for and none of the four without text (real data)', async ({ page }) => {
  test.setTimeout(300_000)
  let listed: [string, string][] | undefined
  page.on('response', async (response) => {
    const url = new URL(response.url())
    if (/\/book_codes_for_lang\/gu$/.test(url.pathname) && url.searchParams.get('with_text') === 'true' && response.ok()) listed = (await response.json()) as [string, string][]
  })
  const offered = await chooseGujarati(page)
  skipUnlessAvailable(offered, 'the real language list does not offer Gujarati in this lane')
  await page.locator('button.next-button:visible').click()
  await expect(page.getByPlaceholder('Search NT books')).toBeVisible({ timeout: 90_000 })
  await expect.poll(() => listed?.length ?? 0, { timeout: 90_000 }).toBeGreaterThan(0)
  const codes = listed!.map(([code]) => code)
  console.log(`GUSTEP2 gu alone: the stack lists ${codes.length} books with text: ${codes.join(' ')}`)
  expect(codes).toContain('luk')
  for (const code of NO_TEXT) expect(codes, `${code} has no text`).not.toContain(code)
  expect(codes.length).toBeGreaterThan(30) // 37 in the data of 2026-12-13

  // the page shows exactly that list: every listed book can be chosen, no unlisted one can
  await expect(bookBox(page, 'luk')).toBeVisible({ timeout: 90_000 })
  const found: string[] = []
  for (const tab of ['nt', 'ot']) {
    if (tab === 'ot') await showOldTestament(page)
    for (const code of [...codes, ...NO_TEXT]) if ((await bookBox(page, code).count()) > 0 && !found.includes(code)) found.push(code)
  }
  console.log(`GUSTEP2 gu alone: the page offers ${found.length} books`)
  for (const code of NO_TEXT) expect(found, `${code} is not offered`).not.toContain(code)
  expect(found.sort()).toEqual([...codes].sort())
})

test('gu plus English, a book gu lacks: step 3 shows the English resource types and the wait message goes away (real data)', async ({ page }) => {
  test.setTimeout(300_000)
  const types: Record<string, string> = {}
  page.on('response', async (response) => {
    const url = new URL(response.url())
    const m = /\/resource_types\/([^/]+)\/([^/]+)$/.exec(url.pathname)
    if (m && response.ok()) types[m[1]] = JSON.stringify(await response.json())
  })
  const offered = await chooseGujarati(page)
  skipUnlessAvailable(offered, 'the real language list does not offer Gujarati in this lane')
  await chooseEnglish(page)
  await page.locator('button.next-button:visible').click()
  await expect(page.getByPlaceholder('Search NT books')).toBeVisible({ timeout: 90_000 })
  await showOldTestament(page)
  let chosen = ''
  for (const code of ['lam', 'ezk', 'dan']) {
    if ((await bookBox(page, code).count()) > 0) {
      await bookBox(page, code).first().check()
      chosen = code
      break
    }
  }
  skipUnlessAvailable(chosen !== '', 'neither Lamentations, Ezekiel nor Daniel is offered for gu plus en in this lane')
  console.log(`GUSTEP2 gu+en: chose ${chosen}`)
  await page.locator('button.next-button:visible').click()
  await page.waitForURL('**/resource_types', { timeout: 90_000 })

  await expect(page.getByText('Acquiring and analyzing resources')).toHaveCount(0, { timeout: 120_000 })
  await expect(page.locator('#resource-types-none')).toHaveCount(0)
  const rows = page.locator('label[for^=lang0-resourcetype-], label[for^=lang1-resourcetype-]')
  await expect(rows.first()).toBeVisible({ timeout: 90_000 })
  const shown = await rows.allInnerTexts()
  console.log(`GUSTEP2 gu+en: answers ${JSON.stringify(types)}; rows shown: ${JSON.stringify(shown)}`)
  expect(types['en'], 'the stack answered for en').toBeDefined()
  const en = JSON.parse(types['en']) as [string, string][]
  expect(en.length).toBeGreaterThan(0)
  for (const [, name] of en) expect(shown.join('\n')).toContain(name) // English's resource types are on the page
  expect(shown.length).toBe(en.length + (types['gu'] ? (JSON.parse(types['gu']) as unknown[]).length : 0)) // and nothing but the answers
})
