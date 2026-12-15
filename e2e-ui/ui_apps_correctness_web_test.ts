// The Passages and STET UIs (frontend-passages, frontend-stet): the steps are gated on what the step needs (FP-1, FP-2), the settings page can be opened directly (FP-3), and the
// document request does not poll for ever (FP-4). The wizard is driven for real on the stack's own data (English, an OT survey, Cebuano); only the task status is stubbed where the
// test needs a job that never ends or ends with nothing.
//   1. FP-1: Passages, language step: Next is off until a language is chosen; passages step: Next stays on (DOC allows a document of no passages).
//   2. FP-2/FP-3: the Passages and STET settings pages opened directly (a bookmark, a reload) answer 200 (the server does not need a window to build them), and Generate is off
//      with nothing chosen (Passages used to POST an empty request and show the server's 422 as a failure).
//   3. FP-4: a job that never ends: the page stops asking after its time limit and says it took too long; a job that says SUCCESS and names no document is not waited for; a person
//      who leaves the page is not followed by the polling.
import { expect, test } from '@playwright/test'
import type { Page } from '@playwright/test'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'

test.use({ viewport: { width: 1200, height: 800 }, locale: 'en-US' })

const CORS = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'access-control-allow-methods': 'GET,POST,OPTIONS' }
const generate = (page: Page) => page.getByRole('button', { name: 'Generate File' })

async function movableClock(page: Page) {
  await page.addInitScript(() => {
    const real = Date.now.bind(Date)
    ;(window as unknown as { __skewMs: number }).__skewMs = 0
    Date.now = () => real() + (window as unknown as { __skewMs: number }).__skewMs
  })
}
const moveClock = (page: Page, ms: number) =>
  page.evaluate((m) => {
    ;(window as unknown as { __skewMs: number }).__skewMs += m
  }, ms)

/** The page asks the browser to warn before leaving only while a document is being made: closing it runs the `beforeunload` handlers, and a warning shows as a dialog. The page is closed afterwards. */
async function leavesWithoutWarning(page: Page): Promise<boolean> {
  let warned = false
  page.on('dialog', (dialog) => {
    warned = warned || dialog.type() === 'beforeunload'
    void dialog.accept()
  })
  await page.close({ runBeforeUnload: true })
  return !warned
}

type App = { name: string; request: string; status: string; toSettings: (page: Page) => Promise<void> }

async function passagesToSettings(page: Page) {
  await page.goto(`${UI}/passages`)
  await expect(page.getByText('English').first()).toBeVisible({ timeout: 90_000 })
  await page.getByText('English').first().click()
  await page.getByRole('button', { name: 'Next' }).click()
  await page.getByLabel('Add OT Survey RG1 Passages').check({ timeout: 90_000 })
  await expect(page.locator('body')).toContainText('Genesis 1:1-2:3', { timeout: 120_000 })
  await page.getByRole('button', { name: 'Next' }).click()
  await expect(generate(page)).toBeEnabled({ timeout: 60_000 })
}

async function stetToSettings(page: Page) {
  await page.goto(`${UI}/stet`)
  await page.getByLabel('English (en)').check({ timeout: 90_000 })
  await page.getByRole('button', { name: 'Next' }).click()
  await page.getByText('Cebuano').first().click({ timeout: 90_000 })
  await page.getByRole('button', { name: 'Next' }).click()
  await expect(generate(page)).toBeEnabled({ timeout: 60_000 })
}

const APPS: App[] = [
  { name: 'Passages', request: '**/passages/document_docx', status: '**/passages/task_status/**', toSettings: passagesToSettings },
  { name: 'STET', request: '**/stet/documents_docx', status: '**/stet/task_status/**', toSettings: stetToSettings }
]

test('FP-1: Passages: Next needs a language', async ({ page }) => {
  test.setTimeout(300_000)
  await page.goto(`${UI}/passages/language`)
  await expect(page.getByText('English').first()).toBeVisible({ timeout: 90_000 })
  const next = page.getByRole('button', { name: 'Next' })
  await expect(next, 'no language chosen: nothing to go on with').toBeDisabled()
  await page.getByText('English').first().click()
  await expect(next).toBeEnabled()
  await next.click()
  await page.waitForURL('**/passages/passages', { timeout: 60_000 })
  await expect(next, 'a language chosen: the passages step may be passed with none (the document then has no passage section)').toBeEnabled()
  await page.getByLabel('Add OT Survey RG1 Passages').check({ timeout: 90_000 })
  await expect(page.locator('body')).toContainText('Genesis 1:1-2:3', { timeout: 120_000 })
  await expect(next).toBeEnabled()
  await next.click()
  await page.waitForURL('**/passages/settings', { timeout: 60_000 })
  await expect(generate(page)).toBeEnabled()
})

for (const [url, what] of [
  ['/passages/settings', 'Passages'],
  ['/stet/settings', 'STET']
]) {
  test(`FP-2/FP-3: the ${what} settings page opened directly is served, and Generate is off with nothing chosen`, async ({ page }) => {
    test.setTimeout(120_000)
    const response = await page.goto(`${UI}${url}`)
    expect(response?.status(), 'the server builds the page (it has no window to add a listener to)').toBe(200)
    await expect(generate(page)).toBeVisible({ timeout: 60_000 })
    await expect(generate(page), 'nothing chosen: nothing to make').toBeDisabled()
  })
}

for (const app of APPS) {
  test.describe(`${app.name}: a job that does not finish (FP-4)`, () => {
    async function stub(page: Page, body: unknown) {
      const polls = { n: 0 }
      await page.route(app.request, (route) => {
        if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS })
        return route.fulfill({ json: { task_id: 'never-ends' }, headers: CORS })
      })
      await page.route(app.status, (route) => {
        if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: CORS })
        polls.n += 1
        return route.fulfill({ json: body, headers: CORS })
      })
      return polls
    }

    test('after its time limit the page stops asking and says it took too long', async ({ page }) => {
      test.setTimeout(360_000)
      await movableClock(page)
      const polls = await stub(page, { state: 'STARTED' })
      await app.toSettings(page)
      await generate(page).click()
      await expect.poll(() => polls.n, { timeout: 30_000 }).toBeGreaterThan(0)
      await expect(page.getByTestId('generate-failure')).toHaveCount(0)
      await moveClock(page, 46 * 60_000)
      await expect(page.getByTestId('failure-text')).toContainText('took too long', { timeout: 30_000 })
      await page.waitForTimeout(1_000)
      const asked = polls.n
      await page.waitForTimeout(12_000)
      expect(polls.n, 'it asked no more after it gave up').toBe(asked)
      expect(await leavesWithoutWarning(page), 'it is not making anything any more: no warning before leaving').toBe(true)
    })

    test('a job that says SUCCESS and names no document is not waited for', async ({ page }) => {
      test.setTimeout(360_000)
      const polls = await stub(page, { state: 'SUCCESS', result: null })
      await app.toSettings(page)
      await generate(page).click()
      await expect(page.getByTestId('generate-failure')).toBeVisible({ timeout: 30_000 })
      const asked = polls.n
      await page.waitForTimeout(12_000)
      expect(polls.n, 'it asked no more after the answer').toBe(asked)
    })

    test('a person who leaves the page is not followed by the polling', async ({ page }) => {
      test.setTimeout(360_000)
      const polls = await stub(page, { state: 'STARTED' })
      await app.toSettings(page)
      await generate(page).click()
      await expect.poll(() => polls.n, { timeout: 30_000 }).toBeGreaterThan(0)
      await page.goBack()
      await expect(generate(page)).toHaveCount(0)
      await page.waitForTimeout(2_000)
      const asked = polls.n
      await page.waitForTimeout(13_000)
      expect(polls.n, 'no status request after the page was left').toBe(asked)
    })
  })
}
