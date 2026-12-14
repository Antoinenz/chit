# Writing style

This applies to every string in the app and every public document in this repo: menus, settings, notifications, the README, the docs and release notes.

Chit's text should read like a person wrote it for someone in a hurry. Most of the rules below come from patterns that make text sound machine-written. The list of those patterns is taken from Wikipedia's [Signs of AI writing](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing) page, plus Apple's and Microsoft's own guidance on UI text. `scripts/check-writing.sh` catches the mechanical ones and runs in CI.

## Say what happens

- Use the plain verb. "Is" and "has" are fine. Don't write "serves as", "stands as", "functions as", "boasts", "features" (as a verb) or "offers" when you mean "is" or "has".
- Name the thing. "Adds 15% GST" beats "handles your tax needs".
- Use numbers and units: "within 14 days", "$100.00", "17 Nov".
- One idea per sentence. Short sentences are fine. A run of sentences all the same length is not: mix them.
- Don't tell the reader why something is important. If it is, the sentence will show it.
- Don't hedge. Write "The PDF isn't where it was saved", not "it seems the file may possibly be unavailable".

## Patterns to avoid

- Contrast set-ups: "not just X, but Y", "it's not X, it's Y", "X rather than Y" when there was no X to begin with.
- Lists of three by reflex. If there are two things, list two.
- A clause tacked on with "-ing" that adds a judgement: "..., making it easy to stay focused", "..., ensuring a smooth experience".
- Vague sources: "experts say", "many users find", "industry reports".
- Wrap-ups: "In summary", "Overall", "In conclusion", "Ultimately".
- Chat-style lines: "Let me know", "I hope this helps", "Great question", "Certainly".
- Filler openers: "Additionally", "Furthermore", "Moreover". Start with the point.
- Puffed-up words for ordinary things. A setting is a setting, not a "powerful feature".

## Words to leave out

These turn up far more in machine-written text than in people's writing. Pick the plain word.

| Avoid | Write instead |
|---|---|
| delve, deep dive | look at, read |
| crucial, pivotal, vital, key (as an adjective) | say what depends on it, or drop it |
| robust, seamless, seamlessly | say what it handles |
| enhance, elevate, bolster | improve, or say how |
| leverage, utilize | use |
| foster, cultivate | help, build |
| showcase, highlight, underscore (as verbs) | show |
| landscape, tapestry, realm, ecosystem (abstract) | drop it |
| intricate, multifaceted, nuanced | say what is complicated about it |
| meticulous, meticulously | careful, or drop it |
| vibrant, rich (as praise) | drop it |
| testament, enduring, lasting legacy | drop it |
| align with, resonate with | fits, matches |
| garner | get |
| valuable insights | say what you learned |
| comprehensive, holistic | complete, or list what it covers |
| streamline, empower, unlock (as a metaphor), supercharge | say what changes |
| effortless, hassle-free, game-changer | drop it |
| ensure | make sure, or say what it does |

A word from the list is fine when it is the literal word for the thing (a "key" in a settings file, a keyboard "key"). The check script has an allow comment for those lines.

## Formatting

- Headings in sentence case: "Sleep and power", not "Sleep And Power".
- No emoji in the UI or the docs.
- Don't bold words inside sentences. Bold is for the one-line description at the top of the README and nothing else.
- No lists made of "**Label:** text" lines. Write a sentence, use a table, or use a subheading.
- No em dashes. Use a colon, a comma, brackets or a full stop. En dashes only in ranges if at all; "5-60 s" with a hyphen is fine.
- Straight quotes and apostrophes (`"` and `'`), not curly ones, in source files.
- Headings only where the reader would want to jump. A two-paragraph document needs none.

## UI text

- Menu items and buttons are verbs: "Make invoice", "Mark as paid", "Check for updates". Not "Generate Invoice Document".
- Name the app only where the system expects it ("Quit Chit").
- Status lines say what is true now: "due in 3 days", "14 days late", "paid 20 Nov".
- Explain a setting in one short line under it, only when the label isn't enough.
- Error messages say what went wrong and what to do: "chit.json could not be read. Chit won't save until this is fixed." No "Oops", no "Something went wrong".
- No exclamation marks.
- Ellipsis (`…`) only on menu items that open a window or ask for more input before acting.
- Dates in lists are short ("17 Nov", with the year only when it isn't this year). Dates on the invoice follow the identity's date style.

## Release notes

Short lines that start with what changed for the user: "Fixed the due date not moving when the invoice date changed." Group them under Added, Changed and Fixed. No marketing.
