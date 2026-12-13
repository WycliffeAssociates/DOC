# When a document reads another Bible resource than the first choice

**What happens.** STET and Passages choose a Bible resource by themselves for each language: the language's preferred type, else the first ULB-like type, else the first USFM type (`doc_lookup::usfm_candidates`). When that first choice has **no verse text at all** for the books the document needs (Gujarati's Unlocked Literal Bible has text for Exodus and Nehemiah only), they read the next type the language offers that has text (Gujarati: Regular). This is unchanged; this task only says so.

**What is said now.** One info finding, `resource_fell_back`, per language that was read from another type (`doc_jobs::resource_fallback::finding`, called by both handlers; no copy of the logic per app):

> For gu the Unlocked Literal Bible was asked for, but it has no verse text for Luke, Exodus, Nehemiah and 2 more; the Regular of the same language was used instead

* In the findings file (`<key>.findings.json`) and, through the shared findings design, on the STET and Passages pages (title "A different Bible text was used", group "About the Bible text") and, for DOC's page, wherever the same file is read. The page text is the kit's wording table row (`frontend-kit/src/findings.ts`, `docs/L10N.md`); the English sentence above is the technical detail.
* Fields: `code`, `severity: info`, `lang`, `asked` and `used` (type codes), `resource` (= `used`, so the page's subject line reads `gu · reg`), `message`. No `origin` (a plain finding). Resource names in the sentence come from `doc_l10n::resource_type_name`; books are named in English, three at most, then "and N more".
* Raised only when the type really changed. A language read from its first choice raises nothing; a language with no Bible type at all raises nothing (the no-verse-text notice says so). The older `resource_type_chosen` finding stays (it says which type was read, always).

**Not in the document.** The existing pattern writes a line into a STET or Passages document only for a language with no verse text at all (`no_verse_text_notice`); the other Bible-text findings (`resource_type_chosen`, the verse numbering) are in the file and on the page only. The fallback text is real verse text, so the document is complete; the finding follows the second pattern. No document, cache key or flag changes (`as_built` and the default are byte-identical); no comparison allowance is needed (the Python-compatible comparison does not see the findings file).

**DOC's own generator** reads the type the person picked and never swaps it, so it has no fallback to report (a picked type with no text gives `usfm_not_found` and an empty section, as before; the book-aware offer list now keeps such a type from being offered for the chosen books).
