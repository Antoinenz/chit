# Using Chit

## The four parts

You is your own details: the name, address and bank account at the top and bottom of every invoice. You can have more than one, for example a personal one and a business one. Each has its own numbering.

Clients are who you bill. Their name and address go under "Bill to".

Jobs are what you bill for: "Stairwell cleaning", "Rent", "Website work". A job holds the charges, the tax, who it's from and who it's to. Making an invoice copies the job into a new invoice.

Invoices is the history. Every invoice keeps its own copy of your details and the client's, so changing your address later doesn't change invoices you already sent.

## Charges

Each charge has a description, a date, a quantity and a price. The amount is quantity times price. The Qty and Price columns only appear on the PDF when some charge has a quantity other than 1.

A charge's date can be:

| Date | On the invoice |
|---|---|
| No date | nothing; the Date column is left off if no charge has one |
| Invoice date | the day the invoice is made |
| Ask each time | Chit asks when you make the invoice, defaulting to today |
| On a date | a fixed day |

Descriptions and notes can hold these, filled in from the invoice date:

| Write | Becomes, for an invoice made on 5 January 2027 |
|---|---|
| `{month}` | January |
| `{last month}` | December |
| `{next month}` | February |
| `{year}` | 2027 |
| `{last year}` | 2026 |

## Tax

None prints a plain total. Add GST puts the tax on top of the prices and shows a subtotal. Prices include GST keeps the total as it is and prints how much of it is tax. The tax is worked out on the subtotal, not charge by charge. The name of the tax (GST, VAT, sales tax) is set under You.

## Repeating jobs

Set a job to repeat and pick the next date. On that day the job shows as ready in the list and in the sidebar. Make the invoice and the next date moves on by one period. A monthly job on the 31st moves to the last day of shorter months.

Tick "Make it for me when I open Chit" and Chit makes the invoice by itself the first time it opens on or after that day. Dates set to "Ask each time" use the invoice date then.

## Numbers and files

Each identity counts its own invoice numbers. The next number, a prefix like `INV-` and how many digits to pad to are under You. You can type a different number when making an invoice; if it's higher than the count, the count jumps past it.

PDFs go in the Invoices folder inside the data folder unless you pick another one. The file name can use `{number}`, `{job}`, `{client}`, `{date}` (2026-11-17), `{dd}`, `{mm}`, `{yy}` and `{yyyy}`. For example, `INVOICE {job} #{number} {dd}-{mm}-{yy}` gives `INVOICE Stairwell cleaning #0014 08-12-26.pdf`. If a file with that name exists, Chit adds " (2)".

## Fixing an invoice

Open it under Invoices and edit anything: dates, charges, tax, notes. Chit tells you the PDF is out of date until you choose Save PDF Again (⌘S or Ctrl+S). Marking an invoice paid or void updates its PDF straight away.

## Your data

Everything is in one file, `chit.json`, in Documents/Chit unless you choose another folder (File, Choose Data Folder). Pick a folder in OneDrive, iCloud Drive or Dropbox to have it on more than one computer, but only open Chit on one of them at a time. Before each save the previous file is copied to `chit.json.bak`.

If `chit.json` can't be read, Chit says so and doesn't save over it.

## Keyboard

| Action | macOS | Windows and Linux |
|---|---|---|
| New job | ⌘N | Ctrl+N |
| New client | ⇧⌘N | Ctrl+Shift+N |
| Make invoice | ⌘↩ | Ctrl+Enter |
| Open PDF | ⌘O | Ctrl+O |
| Save PDF again | ⌘S | Ctrl+S |
| Mark as paid | ⌘K | Ctrl+K |
| Jobs, Invoices, Clients, You | ⌘1 to ⌘4 | Ctrl+1 to Ctrl+4 |
| Show or hide the preview | ⌘P | Ctrl+P |
| Find an invoice | ⌘F | Ctrl+F |
| Duplicate | ⌘D | Ctrl+D |
| Delete (with undo) | ⌘⌫ | Ctrl+Backspace |

## Command line

```
chit --update    check for a new version and install it
chit --version   print the version
```
