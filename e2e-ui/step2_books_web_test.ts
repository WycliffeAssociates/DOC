// DOC's book step (wizard step 2) does not list a book the chosen language has no text for (task doc-rs-step2-hide-empty-books; platform-rs/docs/COMPARISON.md, "The book list
// without the books that have no text").
//
// The page (`frontend/src/routes/books`) asks `GET /book_codes_for_lang/<lang>?with_text=true` (`/shared_book_codes/<l0>/<l1>?with_text=true` for two languages) and shows exactly
// what the answer lists. Which book the server leaves out, and when, is proved by the Rust tests of `doc-lookup` (`restypes`) and of the routes
// (`doc-shell/tests/step2_books_with_text.rs`); here the answer is a stub that honours the flag, so the test shows that the page sends it and lists nothing but the answer, and does
// not depend on the data of the day. Only the first step of the wizard (the language) is the stack's own data.
import { expect, test } from '@playwright/test'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const LANGUAGES = `${UI}/languages`
const API = process.env.API_BASE ?? 'http://localhost:5005'

test.use({ viewport: { width: 1200, height: 800 }, locale: 'en-US' })

// the list as it was (what a call without the flag gets) and the list without the book that has no text (Jude, standing for gu's Nahum, Lamentations, Ezekiel and Daniel)
const AS_IT_WAS = [
  ['mat', 'Matthew'],
  ['luk', 'Luke'],
  ['jud', 'Jude']
]
const WITH_TEXT = AS_IT_WAS.filter(([code]) => code !== 'jud')

test.describe('the book step lists what the server lists for the language', () => {
  test('the request carries with_text=true and a book the server leaves out is not on the page', async ({ page }) => {
    test.setTimeout(240_000)
    const asked: URL[] = []
    await page.route('**/book_codes_for_lang/en**', (route) => {
      const url = new URL(route.request().url())
      asked.push(url)
      return route.fulfill({ json: url.searchParams.get('with_text') === 'true' ? WITH_TEXT : AS_IT_WAS })
    })
    await page.goto(LANGUAGES)
    await expect(page.getByText('English').first()).toBeVisible({ timeout: 90_000 })
    await page.getByText('English').first().click()
    await page.locator('button.next-button:visible').click()
    await expect(page.getByPlaceholder('Search NT books')).toBeVisible({ timeout: 90_000 })

    await expect(page.getByLabel('Luke luk')).toBeVisible({ timeout: 90_000 })
    await expect(page.getByLabel('Matthew mat')).toBeVisible()
    await expect(page.getByLabel('Jude jud')).toHaveCount(0) // the server left it out: nobody can choose it

    expect(asked.length).toBeGreaterThan(0)
    for (const url of asked) {
      expect(url.pathname.endsWith('/book_codes_for_lang/en')).toBe(true)
      expect(url.searchParams.get('with_text')).toBe('true') // DOC's step 2 asks for the list without the books that have no text
    }
  })

  test('a server that does not know the flag (it lists every book) still gives a working page', async ({ page }) => {
    test.setTimeout(240_000)
    await page.route('**/book_codes_for_lang/en**', (route) => route.fulfill({ json: AS_IT_WAS }))
    await page.goto(LANGUAGES)
    await expect(page.getByText('English').first()).toBeVisible({ timeout: 90_000 })
    await page.getByText('English').first().click()
    await page.locator('button.next-button:visible').click()
    await expect(page.getByLabel('Jude jud')).toBeVisible({ timeout: 90_000 })
    await expect(page.getByLabel('Luke luk')).toBeVisible()
  })
})

// The real data of the day (no stub): the stack's own list for Gujarati, with and without the flag. gu is the one language of the live catalog that has books with a repository and
// no chapters (Nahum, Lamentations, Ezekiel and Daniel, recorded 2026-12-13: 41 books listed, 4 of them with no text). The hidden books are written to the log as evidence; the
// assertions hold whatever the data of the day is (a repository that gets chapters stops being hidden): the flag only takes books away, the books it takes away are among
// the four, and Luke (which gu has) stays.
test('the live Gujarati list: only the books with no text go, and Luke stays (evidence in the log)', async ({ request }) => {
  const books = async (query: string): Promise<string[]> => {
    const response = await request.get(`${API}/book_codes_for_lang/gu${query}`)
    expect(response.status()).toBe(200)
    return ((await response.json()) as [string, string][]).map(([code]) => code)
  }
  const plain = await books('')
  const withText = await books('?with_text=true')
  const hidden = plain.filter((code) => !withText.includes(code))
  console.log(`gu step 2: listed ${plain.length} books, with_text=true lists ${withText.length}, hidden: ${hidden.join(', ') || '(none)'}`)
  expect(plain).toContain('luk')
  expect(withText).toContain('luk')
  for (const code of withText) expect(plain).toContain(code) // the flag only takes books away
  for (const code of hidden) expect(['nam', 'lam', 'ezk', 'dan']).toContain(code)
  expect(withText.length).toBeGreaterThan(plain.length - 5)
})

