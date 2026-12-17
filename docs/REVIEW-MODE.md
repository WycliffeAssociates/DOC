# Review mode

A way for native speakers to check the machine-drafted words of DOC, STET and Passages where the words appear, and to answer by downloading a file. It is a feature of the platform, on by default on every
host except the production host (`doc.bibleineverylanguage.org`), so a reviewer who opens a link on a running site needs no setting changed by anyone. With `DOC_REVIEW_MODE=off` nothing in the platform changes.

## What it does

* `https://<host>/?review=fr` (or `/passages/language?review=fr`, `/stet/source_languages?review=fr`) opens a review session in that tab, on any host that is not refused (see below).
* The page shows the language with the machine drafts. Each drafted word is highlighted; clicking one opens a panel with the English, the draft and the choices
  **Looks good**, **Change it to** (a text box) and **Skip**.
* Answers are kept in the browser (autosave; they survive a reload) and nothing is sent anywhere. **Download my answers** writes `fr.csv`: UTF-8 with a byte order mark, the headings
  of the review sheet, one row per word of the language (350: 34 words printed in documents, 316 words of the pages). Looks good is `yes`, Change it is `yes` with the wording in
  `corrected text`, Skip is empty. `python ci/approve_labels.py fr.csv` reads it unchanged.
* **All words** lists every word of the language, grouped as in the sheet, so a word that is not on any page (the document words) can be answered.

## How it is kept off the production host

| layer | what |
|---|---|
| setting | `DOC_REVIEW_MODE` is on unless it is `off`. Off: the API has no review route on any host, the pages ask nothing but one question, answered 404, when the address has `?review=`. To turn review mode off, set `DOC_REVIEW_MODE=off` and recreate the api. |
| deny list | `DOC_REVIEW_DENY_HOSTS` (comma separated host names, no port, matched exactly and in any case; default `doc.bibleineverylanguage.org`). The host is read from `Origin` and `Host` (a request is refused when either is on the list). A host on the list, or no readable host, gets `404` with an empty body. A look-alike name such as `doc.bibleineverylanguage.org.example.net` is not refused. To add a second production name, list both names here and add the name to the two `map` blocks of the gateway file. |
| gateway | `containers/gateway/default.conf` (the file every host runs) answers `404` to `/l10n/review/*` and to any address with a `review` argument when the request is for `doc.bibleineverylanguage.org` (its `Host`, or the `Origin` of a call from that site's page), whatever the settings say. Proved by `ci/check_gateway_review_refuse.sh`; the API's own refusal is proved by `crates/doc-l10n-svc/tests/review.rs` with no gateway. |
| analytics | a review session loads no Google Analytics (the tag is decided in each app's `app.html` from the address and the tab's session); an ordinary visit loads it as before. |
| approval switch | not touched: `DOC_L10N_APPROVAL` stays `required` on a shared host; an ordinary visit is served approved words only. Drafts reach a review session through its own route. |

## Try it on a development machine

```
git clone https://github.com/linearcombination-ai/DOC.git && cd DOC
docker compose up -d
```

Open <http://localhost:8001/?review=fr>. Answer, reload, press **Download my answers**, then `python3 ci/approve_labels.py ~/Downloads/fr.csv --lang fr` (a dry run: nothing is written).

## What the list shows besides the words

* An entry whose English text is only punctuation (today `common_list_separator`) and the two language-name entries have a one-line "What it is" (`DESCRIBED` in `sheet.ts`, words in `strings.ts`); the punctuation is shown in quotes with its spaces visible (`“,␣”`). A unit test fails when a new punctuation-only English label has no description.
* A document word shows the place the code makes certain (`PLACES`), not the generic "Document words" line; the answers file still carries the generic text in its second column, unchanged. A word without an entry keeps the generic line.
* A web word that the area text alone names ("DOC pages", "Passages pages", "STET pages", "All three apps") shows the page or step that shows it (`WEB_PLACES`), read from the frontend code that uses the id; `common_finding_*` and `doc_resource_type_*` already name their place. `NO_PLACE_FOUND` lists the ids with no use found (none today). `sheet.test.ts` fails when a drafted web word has neither. The answers file keeps the area text in its second column.
* A message with a plural is shown as one labelled line per form (`one`, `other`, `when the number is 0`, ...) with a hint that `{count}` stands for a number; English and draft are each read by their own shape. The stored text and the file are unchanged.

## Files

* `frontend-kit/src/review/` the review module (loaded only for a review address on a site that is not refused); `frontend/src/lib/kit/review/` is its byte-identical copy for DOC's own frontend.
* `crates/doc-l10n-svc/src/review.rs` the two routes and the gate; `crates/doc-l10n-svc/tests/review.rs` their tests.
* `e2e-ui/review_mode_web_test.ts` the real-data Playwright test; job `e2e-ui-review` in `.github/workflows/ci.yml`.
