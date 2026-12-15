// DOC's resource-type step offers only what has text for the chosen books (task doc-rs-offer-list-book-aware; platform-rs/docs/COMPARISON.md, "The offer list by the chosen books").
//
// The wizard's step 3 (`frontend/src/routes/resource_types`) asks `GET /resource_types/<lang>/<books chosen in step 2>?for_books=true`, and shows exactly what the answer lists: a
// resource type the server leaves out (it is empty for the chosen language and books) is not on the page, so nobody is offered an empty resource. The server's side of the rule (which
// type is left out, and when) is proved by the Rust tests of `doc-lookup` (`restypes`) and of the route (`doc-shell/tests/offer_by_books.rs`); here the answer is a stub that
// answers by the books it is asked for, so the test does not depend on the data of the day. Only the first group of the wizard (language, books) is the stack's own data.
import { expect, test } from '@playwright/test'
import type { Page } from '@playwright/test'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const LANGUAGES = `${UI}/languages`

test.use({ viewport: { width: 1200, height: 800 }, locale: 'en-US' })

const row = (page: Page, code: string) => page.locator('label[for^=lang0-resourcetype-]', { has: page.getByText(code, { exact: true }) })

/** Through the wizard to the resource types page: English, then the books named (found by their name in the New Testament search). */
async function toResourceTypes(page: Page, books: { search: string; label: string }[], alsoChoose: RegExp[] = []) {
  await page.goto(LANGUAGES)
  await expect(page.getByText('English').first()).toBeVisible({ timeout: 90_000 })
  await page.getByText('English').first().click()
  for (const name of alsoChoose) await page.getByText(name).first().click() // a second language, found by its English name in the list's 'own name (English name)'
  await page.locator('button.next-button:visible').click()
  await expect(page.getByPlaceholder('Search NT books')).toBeVisible({ timeout: 90_000 })
  for (const book of books) {
    await page.getByPlaceholder('Search NT books').fill(book.search)
    await page.getByLabel(book.label).check({ timeout: 90_000 })
  }
  await page.locator('button.next-button:visible').click()
  await page.waitForURL('**/resource_types', { timeout: 90_000 })
}

test.describe('the resource types page offers what the server lists for the chosen books', () => {
  test('the request names the chosen books and asks for the offer by books; a type the server leaves out is not on the page', async ({ page }) => {
    test.setTimeout(240_000)
    const asked: URL[] = []
    // the server's answer by the books it is asked for: for Jude the Bible and the Notes have text, Translation Words has no entry (it is left out); for any other book nothing
    await page.route('**/resource_types/en/**', (route) => {
      const url = new URL(route.request().url())
      asked.push(url)
      const books = url.pathname.split('/').pop()
      return route.fulfill({
        json:
          books === 'jud'
            ? [
                ['tn', 'Translation Notes'],
                ['ulb', 'Unlocked Literal Bible']
              ]
            : []
      })
    })
    await toResourceTypes(page, [{ search: 'Jude', label: 'Jude jud' }])

    await expect(row(page, 'ulb')).toBeVisible({ timeout: 90_000 })
    await expect(row(page, 'tn')).toBeVisible()
    await expect(row(page, 'tw')).toHaveCount(0) // Translation Words is not offered: the server left it out
    await expect(page.locator('label[for^=lang0-resourcetype-]')).toHaveCount(2)

    expect(asked.length).toBeGreaterThan(0)
    for (const url of asked) {
      expect(url.pathname.endsWith('/resource_types/en/jud')).toBe(true) // the books chosen in step 2
      expect(url.searchParams.get('for_books')).toBe('true') // the offer is judged by those books
    }
  })

  test('a language with nothing for the chosen books offers no resource type at all', async ({ page }) => {
    test.setTimeout(240_000)
    await page.route('**/resource_types/en/**', (route) => route.fulfill({ json: [] }))
    await toResourceTypes(page, [{ search: 'Jude', label: 'Jude jud' }])
    // the page has loaded its (empty) list: nothing is offered and nothing is invented
    await page.waitForResponse((r) => r.url().includes('/resource_types/en/'), { timeout: 90_000 }).catch(() => undefined)
    await expect(page.locator('label[for^=lang0-resourcetype-]')).toHaveCount(0)
    // and the page says so: it does not stay on the wait message
    await expect(page.locator('#resource-types-none')).toBeVisible({ timeout: 90_000 })
    await expect(page.getByText('Acquiring and analyzing resources')).toHaveCount(0)
  })

  // The hand test's shape: two languages, a book one of them has no text for, Next. The second language (a stub standing for gu, whose repository has no chapters; the real gu data is in the Rust route test) answers with nothing, en with its offers: the page shows en's.
  test('two languages, one answers with nothing: the page shows the offers of the other and does not wait for the empty one', async ({ page }) => {
    test.setTimeout(240_000)
    await page.route('**/resource_types/fr/**', (route) => route.fulfill({ json: [] }))
    await page.route('**/resource_types/en/**', (route) =>
      route.fulfill({
        json: [
          ['tn', 'Translation Notes'],
          ['ulb', 'Unlocked Literal Bible']
        ]
      })
    )
    await toResourceTypes(page, [{ search: 'Jude', label: 'Jude jud' }], [/\(French\)/])
    // the offers are in one column, the other language has none
    await expect(page.locator('label[for^=lang0-resourcetype-], label[for^=lang1-resourcetype-]')).toHaveCount(2, { timeout: 90_000 })
    await expect(page.getByText('Acquiring and analyzing resources')).toHaveCount(0)
    await expect(page.locator('#resource-types-none')).toHaveCount(0)
    await expect(page.getByText('Unlocked Literal Bible')).toBeVisible()
  })

  test('a language that does not answer well (an error) ends the wait: the other language shows its offers', async ({ page }) => {
    test.setTimeout(240_000)
    await page.route('**/resource_types/fr/**', (route) => route.fulfill({ status: 500, json: { detail: 'broken' } }))
    await page.route('**/resource_types/en/**', (route) => route.fulfill({ json: [['ulb', 'Unlocked Literal Bible']] }))
    await toResourceTypes(page, [{ search: 'Jude', label: 'Jude jud' }], [/\(French\)/])
    await expect(page.getByText('Unlocked Literal Bible')).toBeVisible({ timeout: 90_000 })
    await expect(page.getByText('Acquiring and analyzing resources')).toHaveCount(0)
  })

  test('no language has anything for the books: a message, not the wait', async ({ page }) => {
    test.setTimeout(240_000)
    await page.route('**/resource_types/**', (route) => route.fulfill({ json: [] }))
    await toResourceTypes(page, [{ search: 'Jude', label: 'Jude jud' }], [/\(French\)/])
    await expect(page.locator('#resource-types-none')).toBeVisible({ timeout: 90_000 })
    await expect(page.getByText('Acquiring and analyzing resources')).toHaveCount(0)
  })
})
