// The words of the Passages pages: the English of the `common` and `passages` areas of the platform's web catalog (crates/doc-l10n/catalog/web, read through the
// `$catalog` alias), and the language machinery of the kit. English is what the page is built with; another language is fetched from the API (docs/L10N.md).
import { env } from '$env/dynamic/public'
import { createL10n } from '$kit/l10n/createL10n'
import { askForReview } from '$kit/review/ask'
import common from '$catalog/common/en.json'
import passages from '$catalog/passages/en.json'

export const l10n = createL10n({ english: { ...common, ...passages }, apiBase: env.PUBLIC_BACKEND_API_URL ?? '' })
export const { t, language, direction, languages, setLanguage } = l10n
/** Start the page's language. Review mode (spike): `askForReview` does nothing unless the address has `?review=`. */
export const initL10n = (): Promise<void> => askForReview(env.PUBLIC_BACKEND_API_URL ?? '').then(() => l10n.init())
