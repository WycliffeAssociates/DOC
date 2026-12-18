# Review mode

A way for native speakers to check the machine-drafted words of DOC, STET and Passages where the words appear, and to answer by downloading a file. It is a feature of the platform, on by default on every
host except the production host (`doc.bibleineverylanguage.org`), so a reviewer who opens a link on a running site needs no setting changed by anyone. With `DOC_REVIEW_MODE=off` nothing in the platform changes.

## What it does

* `https://<host>/?review=fr` (or `/passages/language?review=fr`, `/stet/source_languages?review=fr`) opens a review session in that tab, on any host that is not refused (see below).
* The page shows the language with the machine drafts. Each drafted word is highlighted; clicking one opens a panel with the English, the draft and the choices
  **Looks good**, **Change it to** (a text box) and **Skip**.
* Answers are kept in the browser (autosave; they survive a reload) and nothing is sent anywhere. **Download my answers** writes `fr.csv`: UTF-8 with a byte order mark, the headings
  of the review sheet, one row per word of the language (354: 34 words printed in documents, 320 words of the pages). Looks good is `yes`, Change it is `yes` with the wording in
  `corrected text` exactly as the reviewer left it (the spaces at its ends are kept: the list separator is a comma and a space; a wording of white space only is no answer), Skip is empty. `python ci/approve_labels.py fr.csv` reads it unchanged. The `notes for reviewer` column holds the place and the description (below), so that the
  person who reads the file can tell which words the reviewer looked at.
* **All words** lists every word of the language, grouped as in the sheet, so a word that is not on any page (the document words) can be answered.

## Where the answers are kept, and starting over

Answers are kept in the browser's local storage, under the key `doc.review.answers.v2.<lang>` (one key for each language), for the address the reviewer opened (the host and the port): the three apps on that address (DOC, Passages and STET) share them, and they stay after a reload and after a closed tab. A reviewer who tests twice, or shares a computer, starts over with **Clear my answers** in the bar. It asks first, in plain words: what is removed (every answer for this language, in this browser, on this address), that it cannot be undone, and that files already downloaded are not changed. When confirmed it removes the key of the language under review (and its older key, below) and nothing else (other languages, the page's own language choice and the hint's key stay), and the screen starts again at 0 answered. The same can be done without the button in the browser's site data settings for the address.

## Answers and deploys

An answer is an answer to the text the reviewer saw, not to the message id. The word list (`GET /l10n/review/words/{lang}`) sends with each word `english_hash` and `draft_hash`, the first 8 hex digits of the SHA-256 of the two texts (the hash the catalog's states files use), and each stored answer keeps the two it was given for. When a deploy changes the English or the draft of an id, the stored answer of that id is not an answer any more: it is not counted in the progress, the word is yellow again on the page, the file has nothing in `approve?` and `corrected text` for it, and its card says in one quiet line that the text changed after the reviewer answered. A wording the reviewer wrote is not thrown away: it stays in the box of the card, with no choice pressed, and **Change it to** takes it for the text as it is now. Nobody has to press Clear my answers after a deploy.

Answers stored before this (under `doc.review.answers.v1.<lang>`, with no hashes) cannot say which text they were given for. They are read, are not counted and are not written to the file, and each of their cards says so in the same quiet line; an earlier wording is in the box as above. That key is read and not written; Clear my answers removes it together with the new key.

A row of the file that has an answer carries, last in its notes cell, `Answered for: English <hash>, draft <hash>`. `ci/approve_labels.py` refuses the sheet when a row answered `yes` carries hashes that are not the hashes of the catalog's English and draft now (a file downloaded before a change and approved after it), also for a row with a corrected text, whose draft cell it does not otherwise compare. A row without these words (a sheet filled in by hand) is read as before.

## Two tabs

The word list sends the reviewer to three apps, and a second tab is the natural way to visit them. Two or more tabs of one address on one language share the answers and do not undo each other:

* A tab does not write its own copy of the answers. To keep an answer it reads what the browser holds at that moment, puts that one answer in, and writes the result. An answer another tab kept in the meantime stays.
* An open tab is told when another tab answers or clears (the browser's `storage` event) and shows it without a reload: the progress, the colours on the page, the cards. A tab that the browser did not tell (it was frozen, or kept aside by the back button) looks again when it is shown.
* **Clear my answers** in one tab empties every tab of the address for that language. Answers removed with it do not come back from another tab's older copy: the next answer of that tab is added to what the browser holds then, which is nothing. What a tab answers after the Clear is kept.
* When two tabs answer the same word, the later answer is the one kept.

Nothing is stored on a server for this; the browser's storage is the one place.

## What the file's notes column holds

`notes for reviewer` holds, in this order and separated by ` | `: the note "Keep every piece in curly brackets exactly as it is." when the English has a piece in curly brackets; `Where it appears: <the text the screen shows under "Where it appears">` (the page or step for a word of the pages, the place in the document for a document word, else the area); and for the three entries the list describes (`common_list_separator` and the two language names) `What it is: <the description>`. The second column keeps the area text, the other columns and the order of the rows are as before. A row with an answer has one more part at the end, `Answered for: English <hash>, draft <hash>` (see "Answers and deploys"). `ci/approve_labels.py` finds its columns by their headings and reads this one for two things only: whether a row answered `no` starts with "Better:" (an older instruction), and the hashes after `Answered for:`; the place and the description change nothing for it. `python/tests/test_approve_labels.py` runs it on a sheet with these notes and gets the same plan and the same files as with empty notes, and the e2e job runs it on the file the browser wrote.

## Moving between pages

While **Answer mode** is on (the switch in the bar, on at first), pressing a yellow word opens the answer box and the page's own buttons, such as Next, do not act. To go to another page press the Answer mode switch to turn it off, use the page, then turn it on again. The switch says its effect in its label, and the bar shows a short hint about it the first time in a browser (remembered under the key `doc.review.hint.v1`: once per browser, not per page, and not removed by Clear my answers).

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

Until the change that adds this platform is merged, use the branch `rs-default` of the fork: `git fetch origin rs-default && git switch rs-default`, then `docker compose up -d`.

Open <http://localhost:8001/?review=fr>. Answer, reload, press **Download my answers**, then `python3 ci/approve_labels.py ~/Downloads/fr.csv --lang fr` (a dry run: nothing is written).

## What the list shows besides the words

* An entry whose English text is only punctuation (today `common_list_separator`) and the two language-name entries have a one-line "What it is" (`DESCRIBED` in `sheet.ts`, words in `strings.ts`), also written in the notes column of the file; the punctuation is shown in quotes with its spaces visible (`“,␣”`). A unit test fails when a new punctuation-only English label has no description.
* A document word shows the place the code makes certain (`PLACES`), not the generic "Document words" line; the answers file carries the generic text in its second column, unchanged, and this place in its notes column. A word without an entry keeps the generic line.
* A web word that the area text alone names ("DOC pages", "Passages pages", "STET pages", "All three apps") shows the page or step that shows it (`WEB_PLACES`), read from the frontend code that uses the id; `common_finding_*` and `doc_resource_type_*` already name their place. `NO_PLACE_FOUND` lists the ids with no use found (none today). `sheet.test.ts` fails when a drafted web word has neither. The answers file keeps the area text in its second column and carries the page or step in its notes column.
* A message with a plural is shown as one line per form. Each line says which numbers it is used for (for French `one: used for 0, 1` and `other: used for 2 to 999,999 and every other number`), worked out from the browser's own plural rules for the language of that text (`Intl.PluralRules`, English for the English; a language the browser has no rules for keeps the generic labels), and shows the sentence with a real example number in place of `#` (`1 note concernant ce document`), the line as written (with the `#`) under it. The hint says that `#` stands for the number and is kept as it is, and, when the message has pieces in curly brackets, that they are kept too. English and draft are each read by their own shape. The stored text and the file are unchanged.

## Files

* `frontend-kit/src/review/` the review module (loaded only for a review address on a site that is not refused); `frontend/src/lib/kit/review/` is a byte-identical copy of its source files (not its tests) for DOC's own frontend.
* `crates/doc-l10n-svc/src/review.rs` the two routes (the word list with the two hashes of each word) and the gate; `crates/doc-l10n-svc/tests/review.rs` their tests.
* `e2e-ui/review_mode_web_test.ts` the real-data Playwright test; job `e2e-ui-review` in `.github/workflows/ci.yml`.
