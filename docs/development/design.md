# Design

## What Chit replaces

Chit started as a replacement for a Python script that asked for two things (the date the work was done and the invoice number), filled them into a fixed template and saved a PDF. Everything else was typed into the script itself: the address, the client, the one charge, the bank account. Chit keeps the speed of that (pick the job, press Make invoice, confirm the date) and moves everything that was hard-coded into things you set once.

## Layout

Three columns, the way Mail and Notes work: the sections on the left (Jobs, Invoices, Clients, You), a list in the middle, the selected item on the right, and a preview of the page beside it. Each section is one keyboard shortcut away and the menus have every action, so nothing is only reachable by a button.

The preview is drawn from the same list of text and lines the PDF writer uses (`src/layout.rs`), with the same font, so what you see is what gets saved.

Some choices and why:

- Saving is automatic, about half a second after you stop typing. There is no Save button for data. Deleting shows an Undo instead of asking first.
- Totals are worked out as you type, in the editor and on the page.
- Made invoices are copies, not links. Editing your address doesn't rewrite last year's invoices.
- "Ready to invoice" is shown in the list, in the sidebar count and on the job, so a repeating job doesn't get missed.
- Money is stored in cents and quantities as decimals, so sums don't drift.

## Avoiding the generated look

Apps made quickly with AI tools tend to look the same. The common signs, from the design writing listed below, and what Chit does instead:

| Sign | Chit |
|---|---|
| Purple or blue gradients | one muted green, used for the main button, selection and "paid" |
| Emoji as icons | none; text labels and a few plain symbols (× ↑) |
| Rows of identical cards, a big centred hero | lists and forms; empty states are a sentence and a button |
| Inter everywhere | the system font in the window, IBM Plex Sans on the invoice |
| Shadows, glass and glow on everything | flat panels; only the page preview has an edge, so it reads as paper |
| Placeholder names like John Doe or Acme | the screenshots use made-up but ordinary names |
| Wordy, upbeat text | short, plain labels; see [writing.md](writing.md) |

## The invoice page

A4, black text on white, grey for labels, one rule under the column headings and light ones between charges. Your name top left with your details under it, "Invoice" top right with the number and dates. Bill to, the charges, the totals on the right, notes, then how to pay. Columns that would be empty (dates, quantity and price) are left off. A long invoice breaks onto more pages with the column headings repeated and page numbers added.

## Sources

- Wikipedia, [Signs of AI writing](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing)
- The Fountain Institute, [7 tells that a UI is AI-generated](https://pages.thefountaininstitute.com/posts/7-tells-that-a-ui-is-ai-generated)
- Kosta Canatselis, [Spot the slop: a UI designer's guide to fixing AI defaults](https://world.hey.com/kostac/spot-the-slop-a-ui-designer-s-guide-to-fixing-ai-defaults-4c448c9c)
- Built In, [AI makes bad design look good enough](https://builtin.com/articles/ai-design-slop-era)
- Destroy Today, [Redesigning the invoice line item footer](https://destroytoday.com/blog/redesigning-the-invoice-line-item-footer)
- Smashing Magazine, [Invoice like a pro](https://www.smashingmagazine.com/2009/11/05/invoice-like-a-pro/) (old, but the parts about what an invoice must show still hold)
- Stripe, [Creating an invoice explained](https://stripe.com/resources/more/creating-an-invoice-explained)
