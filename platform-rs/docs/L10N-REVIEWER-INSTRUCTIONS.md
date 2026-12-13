# How to review the machine-drafted wording

## What this is

DOC puts a few of its own words around Bible text and study resources: page headings, "Chapter", "Page 1 of 3", the names of resource types, short notes such as "not in this Bible", and the words on its web pages. In your language these words were drafted by a computer. Nobody who reads your language has checked them yet. Until a person like you approves a line, DOC does not use it in a real document. Your approval is what lets it.

None of this is Bible text. A computer does not translate Bible text or any study resource for DOC.

## What you have

One spreadsheet for your language (a file that ends in `.csv`; Excel opens it directly). Each row is one line of wording. The columns are:

| Column | What it is |
|---|---|
| message id | A code name for the line. Leave it as it is. |
| where it appears | In plain words, where a reader sees this line. |
| English source | The English wording the draft was made from. |
| machine draft | The wording to check. |
| notes for reviewer | Write your comments here. It can also hold a short automatic remark; read it, it may point to something to look at. |
| approve? | Your answer: type `yes` if the draft is good as it stands, or `no` if it needs a change. Leave it empty if you are not sure. |
| corrected text | Optional (a sheet made before this column existed does not have it; you can add it as the last column). If the draft is good except for some words, type `yes` and write the whole wording you want here. |

There may be a second sheet for the words on the web pages. It has the same columns.

## What to check

Read the draft as a reader of your language would, next to the English source.

1. **Meaning.** Does it say what the English says? Is it the right idea for the place it appears?
2. **Natural wording.** Would a reader of your language write it like this? Is the spelling right? Is the tone suitable for a document that people will study from?
3. **Terms.** Are words such as "chapter", "verse", "passage", "translation notes" and "translation words" the ones your community uses?
4. **Names of things.** DOC, STET and the names of products stay as they are. Names of resource types may be translated.
5. **Pieces in curly brackets.** Something like `{label}`, `{count}`, `{language}` or `{url}` is filled in by the program (with a chapter number, a language name, a web address). The piece must still be in the draft, spelled exactly the same, with the brackets. You can move it to where it fits your grammar. Do not translate it and do not remove it.
6. **Plurals and forms.** Some lines have a part that changes with a number, written like `{count, plural, one {...} other {...}}`. Keep the words `plural`, `one`, `other`, `few`, `many` and the brackets as they are, and check the sentences inside them. Add or remove forms only if your language needs it, and say so in the notes column.
7. **Direction and script.** The line must be written in the usual script of your language and run in the right direction.

## What not to change

* Do not change the message id, the English source or the column order.
* Do not add or delete rows.
* Do not translate or change anything in curly brackets.
* Do not use another program's translation tool to rewrite lines. Write what you would write yourself.
* Do not approve a line you have not read, or one that you have doubts about. A blank answer is better than a guess.

## How to give your corrections

If a draft is good except for some words, type `yes` in the approve? column and write the whole corrected wording in the **corrected text** column, with the pieces in curly brackets as they are, for example `Texte des versets joints {label}.` The corrected wording, not the machine draft, is what will be approved. Say in the notes column what you changed, if you want to.

If a draft needs a change and you are not sure of the right wording, or you do not want it approved with a change, type `no` and write what you think in the notes column. It stays a draft until someone has agreed a wording with you.

An answer of `yes` with an empty corrected text approves the machine draft exactly as it is on the sheet. If you correct the draft, read your corrected wording once more: it has the same pieces in curly brackets as the English.

## How to return the sheet

1. Save the file in the same format (`.csv`, UTF-8). If your program asks, keep the same file name and choose "CSV UTF-8".
2. Check that every row you looked at has `yes` or `no`.
3. Send the file back to the person who gave it to you, with your name and the date you finished written in your message (not inside the file; DOC does not keep reviewers' names or dates in its files).

## How long it takes

The sheet for the document wording has 34 lines and is usually done in under an hour. The web sheet is much longer (311 lines); it is fine to return the document sheet first and the web sheet later.

## Questions

If you are not sure what a line is for, read the "where it appears" column. If that does not help, write your question in the notes column and leave approve? empty.
