// Two real-stack checks, no stubs (added scope; the rule of the file: drive the real UI, let the data be what it is, assert what really appears).
//
//   1. A Passages document for Gujarati, whose first Bible resource (the Unlocked Literal Bible) has no verse text for the New Testament survey books, so the product reads the next one
//      (the Regular): the page does NOT show "A different Bible text was used" (the line is file-only, docs/RESOURCE-FALLBACK.md), and the findings file of the run (`<key>.findings.json`,
//      downloaded from the file server the way the document is) DOES hold a `resource_fell_back` entry for gu. The real file's entry is logged (`FALLBACK ...`).
//   2. The STET early warning (`no-bible-warning`, docs/L10N.md "The early warning"): source ceb with target en shows no warning and Generate stays enabled; Papuan Malay (pmy, no Bible type)
//      as the source or as the target shows the warning and Generate is disabled (STET's rule: a language with no Bible cannot make a STET document). If the real language lists do not offer
//      a language in this lane the test is skipped with that reason on a developer's machine and fails in CI (`real_data.ts`); the real values are logged (`STETWARN ...`).
import { expect, test } from '@playwright/test'
import type { Page } from '@playwright/test'
import { skipUnlessAvailable } from './real_data'

const UI = process.env.UI_BASE ?? 'http://localhost:8001'
const API = process.env.API_BASE ?? 'http://localhost:5005'
const FILES = process.env.FILES_BASE ?? 'http://localhost:8089'

test.use({ viewport: { width: 1200, height: 800 }, locale: 'en-US' })

/** Tick a language of the real list by its code ("Name (code)"), on whichever tab (gateway or heart) lists it; false when the real list does not offer it. */
async function choose(page: Page, code: string): Promise<boolean> {
  const name = new RegExp(`\\(${code}\\)$`)
  const box = page.getByRole('checkbox', { name }).or(page.getByRole('radio', { name })).first()
  for (const tab of [null, 'Heart', 'Gateway']) {
    if (tab) {
      const button = page.getByRole('button', { name: tab }).first()
      if ((await button.count()) > 0) await button.click()
    }
    // the list renders after the click: give it a moment before deciding the language is not offered
    if (await box.waitFor({ state: 'visible', timeout: 5_000 }).then(() => true, () => false)) break
  }
  if ((await box.count()) === 0) return false
  await box.check()
  return true
}

test.describe('a document that reads another Bible text', () => {
  test('Gujarati Passages: no "different Bible text" message on the page, a resource_fell_back line in the findings file', async ({ page }) => {
    test.setTimeout(900_000)
    let key = ''
    page.on('request', (request) => {
      const m = /\/passages\/findings\/([^/?]+)/.exec(request.url())
      if (m) key = m[1]
    })
    await page.goto(`${UI}/passages/language`)
    await expect(page.getByRole('checkbox').first()).toBeVisible({ timeout: 90_000 })
    skipUnlessAvailable(await choose(page, 'gu'), 'the real language list does not offer Gujarati in this lane')
    await page.getByRole('button', { name: 'Next' }).click()
    await page.waitForURL('**/passages/passages', { timeout: 90_000 })
    await page.getByText("Add NT Survey Reviewers'").click({ timeout: 120_000 })
    await expect(page.getByTestId('shown-passages')).not.toBeEmpty({ timeout: 90_000 })
    await page.getByRole('button', { name: 'Next' }).click()
    await page.waitForURL('**/passages/settings', { timeout: 90_000 })
    await page.getByRole('button', { name: 'Generate File' }).click()
    await expect(page.getByRole('button', { name: /Download/ }).first()).toBeEnabled({ timeout: 840_000 })
    await expect.poll(() => key, { timeout: 60_000 }).not.toBe('') // the page asked for the findings summary of the run

    await expect(page.getByText('A different Bible text was used')).toHaveCount(0)
    await expect(page.getByText(/different Bible text/i)).toHaveCount(0)

    // the findings file of the run, from the file server; the name is the run's key, with or without the `passages_` prefix of the document's name
    let found: { code: string; lang?: string; asked?: string; used?: string; message?: string }[] | undefined
    let where = ''
    for (const name of [`${key}.findings.json`, `passages_${key}.findings.json`]) {
      const response = await page.request.get(`${FILES}/${name}`)
      if (response.ok()) {
        found = (await response.json()) as typeof found
        where = name
        break
      }
    }
    expect(found, `the findings file of the run is on the file server (key ${key})`).toBeDefined()
    const fell = found!.filter((f) => f.code === 'resource_fell_back')
    console.log(`FALLBACK gu: file ${where}, ${found!.length} entries, codes ${[...new Set(found!.map((f) => f.code))].join(' ')}; resource_fell_back: ${JSON.stringify(fell)}`)
    expect(fell.length, 'the findings file has a resource_fell_back line').toBeGreaterThan(0)
    expect(fell.some((f) => f.lang === 'gu')).toBe(true)
    // and the API's own summary of the same file still carries it (the page hides it, the file and the summary keep it)
    const summary = (await (await page.request.get(`${API}/passages/findings/${key}`)).json()) as { code: string }[]
    expect(summary.some((f) => f.code === 'resource_fell_back')).toBe(true)
  })
})

test.describe('the STET early warning on the real language lists', () => {
  const WARNING = (page: Page) => page.getByTestId('no-bible-warning')
  const GENERATE = (page: Page) => page.getByRole('button', { name: 'Generate File' })

  /** Source, Next, target, Next, to the settings page, with the real lists; null (with the reason) when a list does not offer the language. */
  async function toSettings(page: Page, source: string, target: string): Promise<string | null> {
    await page.goto(`${UI}/stet`)
    await expect(page.getByRole('checkbox').or(page.getByRole('radio')).first()).toBeVisible({ timeout: 90_000 })
    if (!(await choose(page, source))) return `the real STET source list does not offer ${source}`
    await page.getByRole('button', { name: 'Next' }).click()
    await page.waitForURL('**/stet/target_languages/**', { timeout: 90_000 })
    await expect(page.getByRole('checkbox').or(page.getByRole('radio')).first()).toBeVisible({ timeout: 90_000 })
    if (!(await choose(page, target))) return `the real STET target list does not offer ${target}`
    await page.getByRole('button', { name: 'Next' }).click()
    await page.waitForURL('**/stet/settings', { timeout: 90_000 })
    return null
  }

  test('source ceb, target en: no warning, Generate enabled', async ({ page }) => {
    test.setTimeout(300_000)
    const why = await toSettings(page, 'ceb', 'en')
    skipUnlessAvailable(why === null, why ?? '')
    await expect(GENERATE(page)).toBeVisible({ timeout: 90_000 })
    await expect(WARNING(page)).toHaveCount(0)
    await expect(page.getByText(/no Bible text in our catalog/i)).toHaveCount(0)
    await expect(GENERATE(page)).toBeEnabled()
    console.log('STETWARN ceb -> en: no warning, Generate enabled')
  })

  test('source en, target pmy: the warning names pmy, Generate is disabled', async ({ page }) => {
    test.setTimeout(300_000)
    const why = await toSettings(page, 'en', 'pmy')
    skipUnlessAvailable(why === null, why ?? '')
    await expect(WARNING(page)).toHaveCount(1, { timeout: 90_000 })
    await expect(WARNING(page)).toContainText('no Bible text in our catalog')
    await expect(GENERATE(page)).toBeDisabled()
    console.log(`STETWARN en -> pmy: warning "${(await WARNING(page).innerText()).trim()}", Generate disabled`)
  })

  // What CI's data returned (run 49454681265): the STET source list does not offer pmy (a language with no Bible cannot be a STET source), so this case cannot reach the settings
  // page. The test asserts that real fact (the route and the page both lack pmy) instead of a warning; if a later catalog offers pmy as a source, it follows the full path and expects the warning.
  test('source pmy, target en: pmy is not offered as a source, else the warning names it and Generate is disabled', async ({ page }) => {
    test.setTimeout(300_000)
    const rows = (await (await page.request.get(`${API}/stet/source_languages`)).json()) as unknown[][]
    const offered = rows.some((r) => r[0] === 'pmy')
    console.log(`STETWARN source list: ${rows.length} languages, pmy offered: ${offered}`)
    if (!offered) {
      await page.goto(`${UI}/stet`)
      await expect(page.getByRole('checkbox').or(page.getByRole('radio')).first()).toBeVisible({ timeout: 90_000 })
      for (const tab of ['Heart', 'Gateway']) {
        const button = page.getByRole('button', { name: tab }).first()
        if ((await button.count()) > 0) await button.click()
        await expect(page.getByRole('checkbox', { name: /\(pmy\)$/ }).or(page.getByRole('radio', { name: /\(pmy\)$/ }))).toHaveCount(0)
      }
      return
    }
    const why = await toSettings(page, 'pmy', 'en')
    expect(why, 'pmy is in the source list, so the page offers it').toBeNull()
    await expect(WARNING(page)).toHaveCount(1, { timeout: 90_000 })
    await expect(WARNING(page)).toContainText('no Bible text in our catalog')
    await expect(GENERATE(page)).toBeDisabled()
    console.log(`STETWARN pmy -> en: warning "${(await WARNING(page).innerText()).trim()}", Generate disabled`)
  })
})
