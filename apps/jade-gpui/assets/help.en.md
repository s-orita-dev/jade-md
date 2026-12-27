# Jade reference

Jade is a note app that keeps **one note per Markdown (`.md`) file** in a folder on your PC. It has no database of its own, so Git, VS Code, File Explorer, and sync tools can work with your notes as plain files.

> [!TIP] Start here
> On the first screen, select “**Open folder**” and choose the folder for your notes. Press `Ctrl+N` to write, and `Ctrl+S` to save.
> To open more folders, right-click an empty area of the sidebar and select “**Open folder…**”.

---

## How Jade stores data

| Type of data | Behavior |
| --- | --- |
| Notes | `*.md` files in the folders you open. Encoding is UTF-8. Line endings (CRLF or LF) and the BOM are saved as they were in the file. New notes use LF |
| Encoding | UTF-8 only. A file that can’t be read as UTF-8 (for example, one saved in Shift_JIS) opens read-only, so garbled text is never saved over it |
| Title | The file name without the extension. When you rename a note, `[[links]]` to it in other notes are updated too |
| Frontmatter | The `---` … `---` block at the top is kept and written back exactly as you wrote it. `tags` is read as tags |
| Skipped | Names that start with `.` (such as `.git`), `images` folders, files over 5 MB, and anything listed in Settings → List → “Excluded items” (`node_modules` by default) |
| Images | Put them in an `images/` folder next to the note and refer to them as `![](images/xxx.png)`. Relative paths written by other tools and `![[name]]` images also show |
| Outside changes | Jade watches the files and rereads changes in batches every 0.4 seconds. If a change conflicts with unsaved edits, a bar above the editor tells you |
| Large folders | The first load shows a count, such as “Loading… (1200)”. Later starts reread only files that changed since last time. The list draws only the rows on screen, so tens of thousands of notes stay fast |

We recommend one folder just for notes (a vault), and opening only that folder.

```text
D:\Vault\            ← open this
├─ infra\
│   ├─ runbook\
│   └─ incident\
├─ dev\
│   └─ snippets\
└─ notes\
```

You can’t open the root of a drive (such as `D:\`), because every `.md` file on the drive would show in the list. If you choose one, Jade offers to use a `Jade` folder inside it instead (`D:\Jade`, created if it doesn’t exist).

### App data location

Jade puts nothing in your note folders.

| Path | Contents |
| --- | --- |
| `%APPDATA%\jade-gpui\ui-state.json` | Window state: open folders, tabs, settings, favorites, unsaved drafts, window position, and so on |
| `%APPDATA%\jade-gpui\cache\` | A copy of the notes read last time, to start faster. If you delete it, the next start just reads every note again |
| `%APPDATA%\jade-gpui\logs\` | A log of unexpected errors (`errors.log`). It never contains note text, though an error message can contain a file path. It is never sent off this PC. When there are new entries, Jade tells you at the next start. You can also open it with “Open error log” in the command palette |
| `%APPDATA%\jade-gpui\capture-window.json` | Position and size of the quick capture window |
| `%APPDATA%\Jade\history\` | Earlier versions saved before each save. This is the same place the Electron version of Jade uses, so both apps’ “Version history” show them |
| `%APPDATA%\Jade\images\` | Images pasted into notes that aren’t saved yet. Same place as the Electron version of Jade |

The first time Jade starts, it copies tabs, drafts, settings, and so on from the Electron version of Jade (`%APPDATA%\Jade\`) once. It never changes the Electron version’s files.

---

## Keyboard shortcuts

### Whole app

| Key | Action |
| --- | --- |
| `Ctrl+N` | New note |
| `Ctrl+S` | Save |
| `Ctrl+Shift+S` | Save over a note that another app has changed |
| `Ctrl+P` | Find a note by name or text and open it (opens in the middle of the window). Notes whose names match come first, followed by notes that contain the words. When nothing is typed, your most recently opened notes show first. `Ctrl+Enter` creates a new note named with what you typed. Start with `@` for headings in this note, `#` for headings in all notes, or `>` for commands |
| `Ctrl+Shift+P` | Command palette (opens the `Ctrl+P` box with `>` typed). When nothing is typed, your 5 most recent commands come first |
| `Ctrl+Shift+F` | Filter the sidebar list by search words. Outside the editor, `Ctrl+K` works too |
| `Ctrl+F` / `Ctrl+H` | Find / replace in the note |
| `F3` / `Shift+F3` | Next / previous match |
| `Ctrl+Alt+Enter` | Replace all, from the replace box |
| `Ctrl+Shift+B` | Show or hide the sidebar |
| `Ctrl+Shift+O` | Info panel (outline, backlinks, and tags) |
| `Ctrl+;` / `Ctrl+-` / `Ctrl+0` | Zoom the body in / out / back to 100%. `Ctrl+=`, `Ctrl++` (Ctrl+Shift+; on a Japanese keyboard), and Ctrl+mouse wheel also zoom. Range is 50–200%. The font size in settings doesn’t change |
| `Alt+←` / `Alt+→` | Back / forward to the note and position you were at. The back and forward mouse buttons work too |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab (also `Ctrl+PageDown` / `Ctrl+PageUp`) |
| `Ctrl+1`–`Ctrl+8` / `Ctrl+9` | Tab 1 to 8 / last tab |
| `Ctrl+W` | Close tab |
| `Ctrl+Shift+E` | Make this tab read-only / editable |
| `Ctrl+\` | Split the window to the right. While split, moves the tab to the other pane |
| `Ctrl+Alt+←` / `Ctrl+Alt+→` | Move to the left or right pane |
| `Ctrl+,` | Settings |
| `Ctrl+Shift+Space` | Show Jade from anywhere. Hides it if it’s already in front. Change the key in Settings → Window → Background |
| `F1` | This help |
| `F5` | Start or stop presentation mode (a view for screen sharing in online meetings) |

### Editing

| Key | Action |
| --- | --- |
| `Ctrl+B` / `Ctrl+I` | Bold / italic |
| `Ctrl+Shift+X` | Strikethrough |
| `Ctrl+E` | Inline code |
| `Ctrl+K` | Link |
| `Ctrl+Alt+1`–`Ctrl+Alt+4` / `Ctrl+Alt+0` | Heading 1–4 / back to body text. Press again to remove |
| `Ctrl+Shift+7` / `Ctrl+Shift+8` / `Ctrl+Shift+9` | Numbered list / bulleted list / checklist. Press again to remove |
| `Ctrl+Enter` | Check or uncheck checklist items (all selected lines at once) |
| `Tab` / `Shift+Tab` | Indent / outdent. In a list, nests the item under the previous one, or moves it back to its parent’s level, and renumbers. In a table, moves between cells. On the first line with nothing to outdent, `Shift+Tab` moves to the title (`Enter` or `↓` returns to the body) |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo (`Ctrl+Shift+Z` also redoes) |
| `Ctrl+Shift+[` / `Ctrl+Shift+]` | Fold / unfold at the cursor |
| `Ctrl+Alt+[` / `Ctrl+Alt+]` | Fold all / unfold all |
| `Ctrl+D` / `Ctrl+Shift+L` | Add the next match to the selection / select all matches (edit them together with multiple cursors) |
| `Alt+click` / `Ctrl+Alt+↑` / `Ctrl+Alt+↓` | Add a cursor (`Esc` goes back to one) |
| `Shift+Alt+drag` | Column (box) selection |
| `Alt+↑` / `Alt+↓` | Move line up / down |
| `Shift+Alt+↑` / `Shift+Alt+↓` | Copy line up / down |
| `Ctrl+Shift+K` | Delete line |
| `Ctrl+Alt+C` | Copy with formatting (the whole note if nothing is selected. See “History and export”) |

Typing `(`, `{`, `"`, or the Japanese brackets `「`, `『`, `（`, `【`, and `《` also inserts the closing bracket. If you select text first, the brackets go around it. `[` and `` ` `` don’t close, because you type them for `[[note links]]` and code blocks.

Select text and type `` ` ``, `*`, `_`, `~`, `$`, or `[` to wrap the selection in that mark (type `*` twice for bold). Select text and paste a URL to make a link: `[selected text](URL)`.

The command palette (`Ctrl+Shift+P`) commands “Sort lines (ascending)”, “Remove duplicate lines”, “Format JSON”, and “Minify JSON” work on the selected lines. With no selection, they work on the code block the cursor is in. Press `Ctrl+Z` to undo.

### Autocomplete

| Type | Suggestions |
| --- | --- |
| `/` | Formats. Narrow the list as you type, like `/h2`, `/todo`, `/table`, or `/sql` |
| `[[` | Notes to link to |
| `[[note name#` | Headings in that note, in order. Choosing one gives `[[note name#heading]]` |
| `#` | Tags in use, most used first |

Choose with `↑` and `↓`, insert with `Enter` or `Tab`, and close with `Esc`. Suggestions don’t appear inside code.

### Tables

| Action | Result |
| --- | --- |
| Click a cell of a rendered table | Edit it in place. `Enter` confirms and moves down, `Tab` / `Shift+Tab` moves to the next / previous cell (`Tab` in the last header cell shows the table as Markdown and moves outside to the right, or moves to the next row if the table has hidden values such as passwords), `Esc` cancels, `Shift+Enter` confirms and starts a new line after the table, `Shift+Alt+arrow` confirms and adds a column or row, and `Ctrl+S` confirms and saves. Confirming also realigns the column widths |
| `Ctrl+click` a cell of a rendered table | Show the table as Markdown (with `\|`) and start editing at that cell |
| `/table` | Pick a size (columns × rows, up to 8 × 8) from a grid and insert it. Choose with the arrow keys and press `Enter` |
| Type only the header row and press `Enter` | Adds the separator row and an empty row, and moves to the first cell (see the example below) |
| Paste cells from Excel or a spreadsheet | Inserts them as a table |
| `Tab` / `Shift+Tab` | Next / previous cell. `Tab` in the last cell adds a row. `Tab` in the last header cell moves just outside the table, to the right |
| Type outside the right edge of the header row (after the last `\|`), then `Tab` / `Enter` | Adds a column with that text as its header. `Tab` moves outside again so you can keep adding columns, and `Enter` moves to the first cell of the second row |
| `Tab` / `Enter` outside the right edge of the header row without typing | Moves to the first cell of the second row without adding a column |
| `Shift+Tab` just outside the header row, or on the empty line below the table | Returns to the table: to the last header cell from the right, or to the last cell from below |
| `Enter` | Move to the row below. In the bottom row, leaves the table and starts a new line after it (an empty bottom row is removed, unless it is the only data row). While editing a cell of a rendered table, `Enter` in a bottom row that has text only confirms |
| `Shift+Enter` | From any cell, leave the table and start a new line after it (also while editing a cell of a rendered table) |
| `Esc` | Move to the line right after the table |
| `Alt+↑` / `Alt+↓` | Swap the row with the one above / below. Outside a table, moves the line |
| `Shift+Alt+→` / `Shift+Alt+←` | Add a column to the right / left |
| `Shift+Alt+↓` / `Shift+Alt+↑` | Add a row below / above. Outside a table, copies the line |
| `Shift+Alt+F` | Format the table (align the column widths). The cursor stays in the same cell |
| Right-click | Add and delete rows and columns, move columns, sort by a column, set column alignment, and format the table |
| “Table” in the command palette (`Ctrl+Shift+P`) | The same actions as the right-click menu, plus “Convert selection to table (tab or comma separated)” for tab- or comma-separated lines, such as pasted CSV. Shown when the cursor is in a table |
| “Sort by this column” | Sorts the data rows by that column, ascending or descending. The header row stays put. Numbers compare as numbers (`1,200` is greater than `10`). Text sorts in Japanese reading order, with Latin letters A→Z. Rows with an empty cell go last. One `Ctrl+Z` undoes it |

~~~text
| Name | Value | Notes |      ← press Enter at the end of this row
| ---- | ----- | ----- |      ← to add the separator row
|      |       |       |      ← and an empty row, ready to type in
~~~

---

## Markdown syntax

Jade uses GitHub Flavored Markdown (GFM), plus its own extensions: `[[note links]]`, tags, callouts, Mermaid, math, footnotes, image widths, and variables.

The line with the cursor shows its Markdown syntax. Other lines show the formatted result. To always show the syntax, turn on “Always show Markdown syntax” in Settings → Editor. Even when it’s on, syntax stays hidden in read-only tabs, and in presentation mode when the body can’t be edited.

Tables, Mermaid diagrams, math, and HTML blocks show their syntax only when the cursor is in them. Moving in with `↑` or `↓` from the line above or below also shows the syntax. Images stay images even with the cursor on them.

While you select by dragging with the mouse, syntax marks don’t appear or disappear. If the selection reaches past a format and ends next to a hidden mark, the mark is selected too. If you select only text inside a format, the marks aren’t selected.

### Headings

~~~markdown
# Heading 1
## Heading 2
### Heading 3
#### Heading 4
~~~

`#` must be followed by a space (`#tag` is a tag, not a heading). Click the ▾ to the left of a heading to fold its section. If the `# heading` at the top of the body matches the title, it’s shown small and faint.

### Text styles

~~~markdown
**Bold**  *Italic*  ***Bold italic***  ~~Strikethrough~~  `Inline code`
~~~

**Bold**  *Italic*  ***Bold italic***  ~~Strikethrough~~  `Inline code`

### Bulleted, numbered, and nested lists

~~~markdown
- Item
  - Indent to nest (Tab)
    - Nested again
1. Step 1
2. Step 2
   - A bulleted list inside a numbered list
~~~

- Item
  - Indent to nest (Tab)
    - Nested again
1. Step 1
2. Step 2
   - A bulleted list inside a numbered list

`Enter` starts the next item. `Enter` on an empty item ends the list.

### Checklists

~~~markdown
- [x] Set up environment
- [ ] Request review
  - [ ] Address comments
~~~

- [x] Set up environment
- [ ] Request review
  - [ ] Address comments

Click ☐ / ☑ or press `Ctrl+Enter` to check or uncheck.

### Quotes

~~~markdown
> Quote
>> Nested quote
~~~

> Quote
>> Nested quote

### Code

Inline code is written `` `code` ``. To include `` ` `` inside, wrap with more backticks, like `` `` a ` b `` ``.

For a block, wrap it in ```` ``` ```` or `~~~` and add a language name after the opening fence for syntax colors. Copy it with the button at the top right.

~~~markdown
```sql
SELECT id, name FROM users WHERE deleted_at IS NULL;
```
~~~

```sql
SELECT id, name FROM users WHERE deleted_at IS NULL;
```

```ts
const sum = (xs: number[]): number => xs.reduce((a, b) => a + b, 0);
```

```powershell
Get-ChildItem -Recurse -Filter *.md | Measure-Object
```

Languages with syntax colors (name or alias):

| Language | Write |
| --- | --- |
| JavaScript / TypeScript | `js` `jsx` `ts` `tsx` |
| Python / Ruby / Go / Rust | `py` `rb` `go` `rs` |
| Java / Kotlin / C# / C / C++ | `java` `kt` `cs` `c` `cpp` |
| SQL / JSON / YAML / TOML / INI | `sql` `json` `yaml` `toml` `ini` |
| HTML / CSS / XML | `html` `css` `xml` |
| Shell / PowerShell / VB | `bash` `sh` `ps1` `powershell` `vb` |
| Dockerfile / nginx / Diff | `dockerfile` `nginx` `diff` |

To write an example that contains a code block, wrap the outside in `~~~` (or 4 or more ```` ` ````).

### Tables

~~~markdown
| Left | Center | Right |
| :--- | :---: | ---: |
| a | b | 100 |
| `code` | **bold** | 2,000 |
~~~

| Left | Center | Right |
| :--- | :---: | ---: |
| a | b | 100 |
| `code` | **bold** | 2,000 |

To use `|` inside a cell, write `\|`. Column widths realign automatically each time you edit.

Bold, italic, code, links, `[[notes]]`, `#tags`, and footnote numbers in a cell look the same as in the body. Math and images in a cell show as Markdown. Clicking a cell edits the cell instead of opening a link.

### Links

~~~markdown
[Text](https://example.com)
<https://example.com>
https://example.com
[[Note name]]  [[Note name#Heading]]  [[Note name|Text]]
[Text](other-note.md)  [Text](../guides/setup.md#heading)
D:\work\spec.xlsx   \\fileserver\share\manual.docx
~~~

- `Ctrl+click` opens a link. A plain click only places the cursor. URLs open in your browser, and file paths open in the app associated with the file. Programs (`.exe`, `.bat`, `.ps1`, and so on) aren’t run. Jade opens the folder that contains them instead.
- `[Text](other-note.md)` is how GitHub, VS Code, and similar tools link to a note. Jade opens the note inside Jade, using the path relative to the folder of the note that has the link. With `#heading`, it jumps to the heading with the same text. Notes outside your open folders don’t open. Renaming a note doesn’t update this kind of link (only `[[Note name]]` links are updated).
- `[[Note name]]` links to another note (the same syntax as Obsidian). Opening a link to a note that doesn’t exist creates that note in the same folder as the current note.
- Type `[[Note name#` to see the headings in that note. Choosing one gives `[[Note name#Heading]]`, which jumps to that heading.
- **Preview**: Hover over `[[Note name]]` for 0.5 seconds to see the linked note in a small window (hold `Ctrl` while hovering to show it at once). `[[Note name#Heading]]` shows only that heading’s section. Clicking or typing closes it.
  - Masked text, such as passwords, stays masked in the window. It doesn’t show in presentation mode.
  - In Settings → Editor → “Link preview”, choose “Show on hover” (default), “Show while holding Ctrl”, or “Don’t show”.
- `[[Note name]]` in a table cell also looks like a link. To add display text, write `[[Note name\|Text]]` so the `|` doesn’t split the column.
- Drop a file from File Explorer to insert a link to it. A `.md` file opens in a tab instead. To insert a link to a `.md` file, hold `Shift` while you drop it.
- You can also open a `.md` file that isn’t in your folders. Drop it on the note or the tab bar. Jade doesn’t copy it: you edit and save the file where it is. Search, tags, and backlinks don’t include notes outside your folders. “Outside your folders” and the file’s location show above the title.

### Images

~~~markdown
![Diagram](images/arch.png)
![Diagram|300](images/arch.png)
~~~

`|300` is the display width (px). You can also drag the handle at the bottom right of the image. The right-click menu also offers Small (200 px), Medium (400 px), Large (640 px), and Original size.

Images you paste with `Ctrl+V` or drop are put in the `images/` folder next to the note when you save. Until then, they show from a temporary folder. PNG, JPEG, GIF, WebP, and SVG are kept as they are. BMP, TIFF, and Print Screen images become PNG. You can paste images up to 20 MB.

Images in notes written with other tools (Obsidian, GitHub, VS Code) also show.

~~~markdown
![Diagram](./assets/arch.png)
![Diagram](../img/arch.png)
![Diagram](images/Pasted%20image%2020261123.png)
![Diagram](<assets/name with spaces.png>)
![[arch.png]]
![[arch.png|300]]
~~~

- The target is a path relative to the note’s folder. Names encoded with `%20` and so on are read too. For a name with spaces, use `%20` or wrap it in `<>`.
- `![[name]]` is Obsidian syntax. Jade looks for the name in the note’s folder, then `images/`, then your open folders, shallowest first.
- Images outside the folders open in the sidebar (paths that leave with `../`) and images on the web (`https://` and so on) don’t show.
- Exporting a folder exports only the images in `images/`. HTML and PDF export embed images written in any of these ways.

- **Size**: An image with no width shows at its original size, up to the body width and 480 px high.
- **View larger**: Double-click, or right-click and select “View larger”, to fill the window. `Ctrl`+mouse wheel zooms, dragging moves, double-click switches between “Fit ⇔ 100%”, and `Esc` closes. The keys `+` `-` `0` `1` and the buttons at the bottom also work. The keys don’t work while the Japanese IME is on.
- **Copy**: Right-click an image or the larger view and select “Copy image” to copy it as PNG. SVG is pasted as PNG on a white background. In the larger view, “Copy visible area” copies only the part you see.
- **Edit the Markdown**: A line with only an image stays an image even with the cursor on it. To change the Markdown (`![…](…)`), right-click the image and select “Show markup and edit”.
- **Images within text**: Drawn between the words. Place the cursor on one to see its Markdown.

### Horizontal rules

~~~markdown
---
~~~

### Escaping

To show a mark as is, put `\` in front of it.

~~~markdown
\*not bold\*   \# not a heading
~~~

\*not bold\*   \# not a heading

### Callouts

Write `[!type]` on the first line of a quote to get a colored box. Text after the type becomes the title.

~~~markdown
> [!NOTE] Note
> Body
~~~

> [!NOTE] NOTE (info / abstract / summary)
> Notes and references

> [!TIP] TIP (hint / success / check / done)
> Tips and finished items

> [!IMPORTANT] IMPORTANT (question / faq)
> Important points and questions

> [!WARNING] WARNING (caution / attention)
> Cautions

> [!DANGER] DANGER (error / bug / failure)
> Warnings and failures

Put `-` or `+` right after the type to make a **foldable callout** (the same syntax as Obsidian). Use it to fold long logs or notes down to their title.

~~~markdown
> [!NOTE]- Full log (folded when opened)
> ERROR 2026-01-15 connection refused
> - You can write **regular Markdown** inside

> [!TIP]+ Details (unfolded when opened)
> Body
~~~

- Click the ▾ / ▸ at the left of the line to fold or unfold. With the cursor on the title line, `Ctrl+Shift+[` / `Ctrl+Shift+]` also works.
- Folding doesn’t change the text, so the note doesn’t become unsaved. It works in read-only tabs too. When you open the note again, each callout goes back to what its mark says (`-` folded, `+` unfolded).
- A folded callout unfolds when the cursor or a search match moves into it.
- PDF and print show every callout unfolded.

### Mermaid (diagrams)

Set a code block’s language to `mermaid` to show it as a diagram while the cursor is outside it. Click it to edit the source. Diagrams are redrawn to match a light or dark theme.

~~~markdown
```mermaid
flowchart LR
  A[Request] --> B{Approved?}
  B -- Yes --> C[Done]
  B -- No --> A
```
~~~

```mermaid
flowchart LR
  A[Request] --> B{Approved?}
  B -- Yes --> C[Done]
  B -- No --> A
```

```mermaid
sequenceDiagram
  Client->>API: POST /orders
  API->>DB: INSERT
  DB-->>API: OK
  API-->>Client: 201 Created
```

Sequence, class, state, ER, Gantt, pie, mind map, and other Mermaid 11 diagrams work as written.

- Until a diagram is drawn, its source text shows.
- A diagram with a mistake shows as text, with “Couldn’t draw the diagram: reason” below it.
- An empty block and a block that isn’t closed show as text.
- Diagram text is drawn in Yu Gothic UI.

### Math

Write LaTeX math inline with `$…$`, or on its own lines between `$$` lines. KaTeX draws it. Click it to edit the formula.

~~~markdown
The mean is $\bar{x} = \frac{1}{n}\sum_{i=1}^{n} x_i$.

$$
\sigma = \sqrt{\frac{1}{n}\sum_{i=1}^{n}(x_i - \bar{x})^2}
$$
~~~

The mean is $\bar{x} = \frac{1}{n}\sum_{i=1}^{n} x_i$.

$$
\sigma = \sqrt{\frac{1}{n}\sum_{i=1}^{n}(x_i - \bar{x})^2}
$$

- Block math is centered. Inline math lines up with the text around it.
- Mistakes show in red.
- It isn’t math if there’s a space right after the opening `$` or right before the closing `$`, or if a letter or digit follows the closing `$`. So “$5 and $10” stays an amount, and “$HOME and $PATH” stays as variables.
- A line that starts with `$$formula$$` and continues with text isn’t block math. To make it block math, leave only `$$formula$$` on the line.
- To write `$` as is, write `\$`.

### Footnotes

Write `[^name]` in the text and `[^name]: description` at the start of any line. A number name (`[^1]`) shows as a superscript number. Click it to jump to the description (on a line that shows its Markdown, `Ctrl+click`).

~~~markdown
Jade works with local files[^1].

[^1]: It has no database of its own.
~~~

A name that isn’t a number (`[^note]`) isn’t superscript. It shows at the same size as the text.

### HTML

An HTML block written from the start of a line (`<details>`, `<div>`, `<table>`, and so on) shows as HTML while the cursor is outside it. `<script>`, `on…` attributes, `style`, and similar are removed before it shows. HTML and PDF export also remove `<script>` and similar.

~~~markdown
<details><summary>Full log</summary>
<pre>ERROR 2026-01-15 connection refused</pre>
</details>
~~~

<details><summary>Full log</summary>
<pre>ERROR 2026-01-15 connection refused</pre>
</details>

- Links work. Click `<summary>` to open or close `<details>`. Clicking anywhere else shows the Markdown.
- Images in `images/` show. Images on the web show as a text placeholder with their description.
- Line height is 1.75.

Only blocks like these show as HTML:

- Written from the start of a line, from the opening tag to the closing tag, **with no blank lines** in between
- With HTML inside too. Markdown inside an HTML block (`- item`, `**bold**`, and so on) isn’t formatted. It shows as plain text with its marks

A `<details>` written the way it often is on GitHub, with a blank line after `<summary>` and Markdown inside, shows as Markdown text. To put a list in a folded block, write it in HTML, like `<ul><li>…</li></ul>`. To write Markdown inside, use a foldable callout `> [!NOTE]- Title` instead.

~~~markdown
<details><summary>Steps</summary>
<ul><li>Stop the service</li><li><b>Restore the settings</b></li></ul>
</details>
~~~

In HTML and PDF export, `<details>` with blank lines and the Markdown inside are output as HTML as they are.

### Frontmatter

~~~markdown
---
tags: [infra, db/postgres]
created: 2026-01-15
---
~~~

Frontmatter at the top of a note is saved exactly as you wrote it. You can write `tags` as `[a, b]`, `a, b`, or a list (`  - a`).

Frontmatter `tags` show as chips in the tag row below the title. Remove one with ×, and add one with “+ Tag”. The change is written to the file right away, and unsaved changes in the body stay as they are. Click a chip to filter by that tag. Other fields are kept as you wrote them.

---

## Tags

Write `#tag-name` in the body, or list it in the frontmatter `tags`, to add a tag.

~~~markdown
#howto #infra/db #fy2026
~~~

- Use `/` for nested tags. Filtering with `tag:infra` includes `infra/db`.
- Tags in table cells also show as chips.
- Open **Tags** in the sidebar to list the tags in use, one per line, by name. The first 8 show, and “Show N more” shows the rest. The number that appears when you hover over a row is the **number of notes** with that tag (a note counts once however many times it uses the tag). Click a tag name to filter by it, and click again to clear the filter. The tag you’re filtering by stays visible even when Tags is collapsed.
- A nested tag such as `infra/db` shows as `db` indented under `infra`. The `infra` row appears even if no note uses `infra` by itself. A parent’s number counts notes with the parent tag or any child tag, and clicking it filters to notes with any of them.
- Tags for a state, such as `#todo` or `#to-check`, let you check how many are left by opening Tags.
- The tags in the info panel (`Ctrl+Shift+O`) show every tag as a chip.
- **Rename a tag**: Right-click a row under “Tags” in the sidebar to get a box for the new name. Enter a name to rename the `#tag` and the frontmatter `tags` in every note at once. Before it changes anything, Jade shows how many notes it will rewrite. If there are child tags (`#parent/child`), you can choose whether to rename them too. Afterward, “Undo” in the notice at the bottom of the window reverts it, and each note’s version history keeps the earlier version. Things that aren’t tags, such as text in code, aren’t changed. Notes with unsaved edits are skipped, and Jade lists them at the end.
- Only a `#` at the start of a line or after a space, bracket, or comma starts a tag (`a#b` isn’t a tag).
- **Not tags**: text in code, numbers only (`#1`), and color codes (`#fff`, `#1e1e1e`, `#abcdef80`, and other 3-, 4-, 6-, or 8-digit hex values).
- Words that read as 3-, 4-, 6-, or 8-character hex values (only 0–9 and a–f), such as `#cafe`, `#bad`, and `#face`, are treated as color codes and aren’t tags. Put tags like these in the frontmatter `tags` instead. A word with other letters or a different length, such as `#coffee`, is a tag.

---

## Status

A note can have one status: Active, On hold, Done, or Dropped. A status is optional. Unlike tags, a note has only one, you can see it in the list, and one action changes it.

| Status | Frontmatter value | In the list |
| --- | --- | --- |
| Active | `active` | Filled circle |
| On hold | `on-hold` | Pause mark |
| Done | `done` | Check mark. The title is dimmed |
| Dropped | `dropped` | × mark. The title is dimmed |

- **In the note**: The status chip is the first item in the tag row below the title. Each click on it moves to the next status: none → Active → On hold → Done → Dropped → none. A note with no status shows “+ Status”. If no note in the vault has a status yet, it doesn’t show. Set the first one with the right-click menu or the command palette, described next.
- **Change it**: Right-click a note in the list and choose from “Status” (or use “Set note status: …” in the command palette). Choose “None” to remove the status. The change is written to the file right away, and “Undo” in the notice at the bottom of the window reverts it. Unsaved changes in the body aren’t touched.
- **How it’s saved**: As `status: active` and so on in the frontmatter at the top of the file. It’s plain Markdown, so other apps can read it, and you can write it by hand. Other frontmatter fields aren’t changed.
- **In the list**: Notes with a status show its mark at the right end of the row. Values other than these four (such as `status: wip`) show no mark.
- **Status in the sidebar**: Open “Status” in the sidebar to list the statuses in use (hover over a row to see the count). Click a row to show only notes with that status, and click again to clear it.
- **Search**: Writing `status:active` in search also shows only notes with that status. Use `-status:done -status:dropped` to leave out finished notes.
- You can’t change the status of a note in a read-only tab, or in presentation mode.

---

## Home page

When no note is open (after you close every tab, or when Jade starts), Jade shows today’s date as a heading and lists the notes you often go back to, one per line. Click a line to open that note.

| Section | Notes |
| --- | --- |
| Active | Notes whose status is “Active” (up to 8), most recently updated first |
| Recently opened | Most recently opened first (up to 10, the same order as `Ctrl+P`). If you haven’t opened anything yet, “Recently updated” notes show instead, most recently updated first |

- Each line shows the status mark, the title, the start of the body, and when it was updated (such as “5 minutes ago” or “Yesterday”).
- Notes in hidden folders don’t show. The home page doesn’t show in presentation mode.

When no folder is open, the Welcome page shows instead. Choose a folder with “Open folder”, or open this help with “Read the guide”.

---

## Search

Use “Search” in the sidebar or `Ctrl+P` to find notes by name or text. Filtering the sidebar list (`Ctrl+Shift+F`) looks in titles and body text. Up to 3 matching lines show under each note (“N more lines” if there are more). Click a line to go to it.

| Syntax | Meaning |
| --- | --- |
| `A B` | Contains both A and B |
| `A OR B` | Contains A or B |
| `-A` | Doesn’t contain A |
| `"A B"` | The exact phrase |
| `folder:name` | Filter by folder name |
| `tag:name` / `#name` | Filter by tag |
| `title:word` | Titles only |
| `code:word` | Inside code blocks only |
| `lang:sql` | Notes with a code block in that language |
| `status:active` | Notes with that status. Japanese status names work too. `-status:done` leaves out Done |
| `/regex/` | Regular expression. Case-sensitive. `/…/i` ignores case. Write spaces as `\s` |

The button to the right of the “Folders” heading in the sidebar switches the order of search results and the tree between Name and Date modified (newest first).

In find in note (`Ctrl+F`), **Aa** matches case and **.*** turns on regular expressions. Replace (`Ctrl+H`) supports back-references such as `$1`. Press `Enter` or “Replace” to replace one at a time, or `Ctrl+Alt+Enter` or “Replace all” to replace them all. One `Ctrl+Z` undoes a replace all.

---

## Variables and secrets

### Copy with variables

Write `{{name}}` in a code block, and the copy button asks for values and copies the text with the values filled in.

~~~markdown
```bash
ssh {{user=admin}}@{{host}} -p {{port:22,2222}}
```
~~~

- `{{name}}`: enter a value
- `{{name=default}}`: with a default value
- `{{name:A|B|C}}`: choose from options. In a table, `|` splits columns, so write `{{name:A,B,C}}`

In the window, `Tab` moves to the next box, `Enter` copies, and `Esc` cancels. You can also choose “Copy with variables”. The last value you entered is remembered for each variable name and used as the next default. Values for passwords and similar variables aren’t remembered. A variable left empty stays as `{{name}}`.

Text with spaces or dots, such as `{{ .Values.x }}` (template syntax), isn’t a variable.

### Masked secrets

On a `key: value` line or in a table cell, when the key is `password`, `token`, `secret`, `api key`, `パスワード`, or similar, the value is hidden as ●●●. To copy the value, `Ctrl+click` it in the body, or use the copy button that appears when you hover over a table cell. A plain click doesn’t copy, so a click meant to place the cursor never leaves a password in the clipboard or its history. Click a masked table cell to edit it with the value still hidden. HTML and PDF export and printing also have masked versions.

---

## History and export

- **Save status**: The bottom right of the pane (left of the character count) shows “Unsaved changes”, “Saved 14:32”, “Auto saved 14:32”, and so on. If a save fails, it shows “Couldn’t save” until the next save succeeds.
- **Changes from other apps**: If another app changed the note you’re saving, Jade tells you instead of saving. Press `Ctrl+Shift+S` to save over it.
- **Unsaved drafts**: What’s in an unsaved tab stays as a draft after you close it, and comes back as a tab the next time Jade starts. Save a restored draft to keep it.
- **Delete**: Right-click a note in the list and select “Delete note” to move the file to the Recycle Bin. “Undo” appears at the bottom of the window. Jade asks first only when there are unsaved changes.
- **Rename and move**: Right-click a note in the list and select “Rename…” or “Move note”. When you rename, Jade checks the `[[old name]]` links in other notes and then updates them. When you move, the `images/` images the note uses are copied to the new folder too. A note with unsaved changes is saved first.
- **Version history**: Each save that changes the content keeps the previous version. Right-click a tab and select “Version history (restore an earlier version)” (also in the command palette). Choose a version in the list on the left to see the differences, and select “Restore this version” to put that version in the editor. `Ctrl+S` keeps it, and until you save, `Ctrl+Z` undoes it. You can’t restore into a read-only tab, so make it editable first.
- **Export**: Use “Export note (HTML, embed images)”, “Export note (PDF)”, and “Print note” in the command palette to export to HTML or PDF, or print. Images, Mermaid diagrams, and math are included. Each has a masked version. To write a saved note to a .md file, right-click it in the list and select “Export note” → “Markdown (.md)”.
- **Copy with formatting**: `Ctrl+Alt+C` copies the selection and keeps its headings, tables, lists, and code. You can also select text, right-click it, and select “Copy with formatting”, or use “Copy with formatting (for Teams, Outlook, Word)” in the command palette. With no selection, it copies the whole note. Paste it into Teams, Outlook, Word, and so on. Images and Mermaid diagrams go in as pictures, and math stays as its source text. If the selection starts partway through a table, the header row is included. Values such as passwords are copied as they are, the same as with `Ctrl+C`. Places that take only text (such as Notepad) get the Markdown. `Ctrl+C` always copies the Markdown.
- **Copy path**: Right-click a note in the list and select “Copy path” to copy its real path (such as `D:\Vault\dev\memo.md`). “Copy note path” in the command palette does the same.
- **Show in File Explorer**: Right-click a note in the list and select “Show in File Explorer” to open File Explorer with the file selected (also in the command palette).
- **Templates**: Choose a folder in Settings → Notes & tabs → “Template folder”, and the notes in it become templates. Right-click a folder or note, select “New note from template…”, and choose one to create a new note with its content. `%date%` (2026-01-15), `%time%` (09:30), and `%title%` (the new note’s title) in the template are replaced when the note is created. Frontmatter such as `tags` is carried over. If the template has `title: Meeting notes %date%`, the note gets that name.
- **Format guide for AI**: Right-click the top folder in the sidebar and select “Add format guide for AI (AGENTS.md)” (also in the command palette). Jade puts `AGENTS.md` (a description of Jade’s format) and `CLAUDE.md` (one line that says to read AGENTS.md; left alone if it already exists) directly in that folder. When Claude Code or Codex works in the folder, it writes notes in Jade’s format: tags, `[[links]]`, callouts, where images go, and so on.
- **Import**: Select “Import files” in the command palette and choose files, or drop files or folders on the sidebar. A list compares them with your notes, and you choose “Add”, “Overwrite”, “Add as a copy”, or “Skip” for each one.
- **Export a folder**: Right-click a folder in the sidebar and select “Export this folder” to export it with its subfolders and images.

---

## Files other than notes

### Show them in the list

In Settings → List → “File types in tree”, enter extensions of other files to show in the list along with notes (.md), separated by spaces (for example, `svg png pdf xlsx`). They show in the list when you close settings. By default it’s empty and only notes show. Jade doesn’t read their content, so search and tags don’t include them.

- **Images** (svg, png, jpg, gif, webp, bmp): Click to open in a tab, like a note. `Ctrl`+mouse wheel zooms, dragging moves, and double-click switches between “Fit ⇔ 100%”. Right-click to copy the image. While zoomed in, “Copy visible area” also works.
- **Other files** (pdf, xlsx, html, txt, and so on): Double-click, or select “Open” at the right end of the row, to open the file in its default app.
- Programs and scripts (exe, bat, ps1, py, and so on) aren’t run. Jade opens the folder that contains them instead.

### Show on Box.com

Right-click a note or folder inside your Box Drive folder (for example, `C:\Users\taro\Box`) and select “Show on Box.com” to open it on Box in your default browser. This is handy for Excel previews, sharing settings, and so on.

- “Copy Box link” copies the Box.com URL, for example to paste in a chat.
- For the open note, you can also use “Show note on Box.com” and “Copy Box link to note” in the command palette (`Ctrl+Shift+P`).
- If you’re signed in to Box in your usual browser, it opens right away. You don’t need to sign in again in Jade.
- Something you just created can’t be opened until it’s uploaded to Box. Wait a moment and try again.

---

## The window

### Top bar

- There’s no title bar with the app name. The top bar holds, from the left: the button that shows or hides the sidebar, the settings gear, the tab bar of each pane, and at the right end the button for the info panel and the minimize, maximize, and close buttons.
- Drag an empty part of the top bar to move the window. Double-click to maximize or restore it. Even with many tabs, there’s always room to drag to the left of the minimize button.
- The button that shows or hides the sidebar stays at the top left when the sidebar is hidden. With the sidebar hidden, the body reaches the left edge of the window.
- The folder of the open note shows just above the title (folder / …). Click it to open the same search window as `Ctrl+P`.
- The sidebar is a single column. From the top, it has search, “New note”, “Status”, “Tags”, favorites, and folders. Everything below search scrolls together. Click “Status”, “Tags”, or the favorites or folder heading to expand or collapse it.
- With one folder open, its heading is “Folders”. With two or more, each heading is the folder’s name. Right-click a heading for that folder’s menu. The sort and new folder buttons are to the right of the heading.
- The folder with a light background is where new notes go. A note’s status mark shows at the right end of its row.
- The settings gear is at the right end of the sidebar’s top row. While the sidebar is hidden, open settings with `Ctrl+,` or “Settings” in the command palette.
- When the tab bar is narrow, the +, lock, and close split buttons collapse into one “…” button. Select “…” to choose new note, read-only, or close split. While the tab is read-only, the lock mark stays visible.
- When the window is narrow and split, the sidebar folds away for the moment. Your show or hide setting doesn’t change, and the sidebar comes back when the window is wider. While folded, the sidebar button still opens it.
- Notices appear at the bottom center of the window and stay until you close them.

### Tabs

- **Preview tabs**: Clicking a note in the list opens it in a preview tab, with the tab name in italics. Opening another note from the list replaces that tab, so tabs don’t pile up. Clicking the tab or editing the note makes it a regular tab.
- **Pin**: Right-click a tab and select “Pin tab” to move it to the left end, with a pin in place of its close button. Middle-click and “Close others (except pinned)” don’t close it. Click the pin to unpin it. Pins stay after a restart.
- **Read-only**: The lock button at the right of the tab bar, or `Ctrl+Shift+E`, makes the tab read-only. The body, title, and tags can’t be changed, and a lock shows in front of the tab name. This prevents typing by accident while you follow a procedure. Markdown syntax stays hidden, even on the line with the cursor and even when “Always show Markdown syntax” is on. It’s set per tab and stays after a restart. Press it again to make the tab editable.
- **Reorder**: Drag a tab to change the order. Drop it on the other pane’s tab bar to move it to that pane.
- The “+” at the right of the tab bar creates a new note.

### Presentation mode

A view for sharing a note on screen in an online meeting. Like a PowerPoint slide show, press `F5` to start and `F5` again to stop. While presenting, the “Exit” button in the bar at the top also stops it.

| Item | In presentation mode |
| --- | --- |
| Hidden | The sidebar, the tab bar, the info panel, and the other pane, so other notes’ names don’t show. The home page doesn’t show either |
| Notes you can open | Only notes in the folder of the note that was open when you started, and its subfolders. Notes outside it don’t appear in `Ctrl+P` and don’t open from back, links, or anywhere else |
| Editing | Every tab becomes read-only. Each goes back to how it was when you stop. Masked text, such as passwords, stays masked even with the cursor on it |
| Link preview | Doesn’t show |

The window’s position and size don’t change. The layout, such as whether the sidebar shows, goes back to how it was when you stop. After a restart, Jade starts with presentation mode off.

### Favorites

- Right-click a note in the list and select “**Add to favorites**” to list it under “Favorites” in the sidebar. Remove it from the same menu.
- Favorites are listed in the order you added them. Drag a row onto another row to reorder them. Click the section title to show or hide it.
- When nothing is typed in `Ctrl+P`, favorites come first.
- A note stays a favorite when you rename or move it in Jade. Favorites are kept in `%APPDATA%\jade-gpui\ui-state.json`. Nothing is written to your note folders.

### Split view

- `Ctrl+\` moves the current tab to a new pane on the right.
- Drag the divider between the panes to change their widths (double-click to make them equal again).
- “Close split” at the right of a pane’s tab bar, or closing the last tab in a pane, closes the split. The same note can’t be open in both panes.
- The split and the tabs in each pane stay after a restart.

### Info panel

Open it with `Ctrl+Shift+O`, or with the button to the left of minimize at the right of the top bar. It shows the **Outline** (the headings), **Backlinks** (notes that link to this note, with the linking lines), and **Tags**.

### Quick capture window

A small note window you can keep on top of other apps. The Electron version of Jade doesn’t have it.

- Right-click the tray icon and select “Quick note” to show or hide it. To use a key as well, choose `Ctrl+Alt+N` for “Quick capture shortcut” in Settings → Window → Background (it works even when the main window is hidden).
- Write, then press `Ctrl+Enter` (or `Ctrl+S`) to save it as a new note in the top folder of the sidebar. The name comes from the first line. After saving, the window is empty again.
- `Esc` and × only hide the window. What you wrote stays.
- The window opens at the same position and size next time.

### Background

Selecting × hides Jade in the system tray instead of quitting. `Ctrl+Shift+Space` brings it to the front, even over other apps (press it again while Jade is in front to hide it). Left-click the tray icon to show or hide Jade. Right-click it for “Open”, “Quick note”, and “Exit”.

### Settings

Open settings with `Ctrl+,`, the gear at the top right of the sidebar, or “Settings” in the command palette. Changes take effect and are saved right away. Press `Esc` to close.

Switch pages (Appearance, Editor, Notes & tabs, List, Window, About) with the boxes along the top. Change numbers with the − and + buttons.

| Settings page | What you can set |
| --- | --- |
| Appearance | Language (Match system, Japanese, or English. Match system uses Japanese when the Windows display language is Japanese, and English otherwise). Mode (Match system, Light, or Dark. Match system by default. The themes are Stone Light and Stone Dark). Frosted glass (lets the desktop show through behind the window. Off by default). Syntax colors (Theme colors, Dawn, Dusk, or a scheme you saved). Interface font size |
| Editor | Font size, title font size, line height, body width. Body area (use the full width of the editor, or limit the body to the body width and center it). Show line numbers (off by default). Always show Markdown syntax (off by default). Highlight the cursor line (off by default). Show the formatting toolbar (off by default). Link preview |
| Notes & tabs | Where new notes are saved (when you press `Ctrl+N`, the **+** next to the tabs, or **New note** in the sidebar). Default title (Empty, Today’s date, or Today’s date and time). Template folder. Auto save (saves a set number of seconds after you stop typing. Off by default. New notes, read-only tabs, and notes changed by other apps aren’t saved automatically) and its delay |
| List | Excluded items (one per line, a name or a pattern like `*.log`. `node_modules` by default). File types in tree. Both are reread when you close settings. Full path (shows the full path of the note under the pointer at the bottom of the sidebar. Off by default). Show hidden folders (folders you hid by right-clicking them in the list and selecting “Hide this folder”) |
| Window | On startup, open (Tabs from last time, or the Welcome page). Show Jade shortcut (`Ctrl+Shift+Space` by default. You can also choose “None”. A key another app uses can’t be registered). Quick capture shortcut (“None” by default. You can choose `Ctrl+Alt+N`). When closing the window (Hide in tray (keep running) by default, or Quit) |
| About | Version. Update source (the shared folder that holds releases. When Jade starts and a new version is there, a notice at the bottom of the window tells you. If it’s empty, Jade doesn’t check). App data location (Open) |

Open this help with `F1` or “Open help” in the command palette. It opens as a read-only “Help” tab. Like a note tab, you can close it, split it, and pin it. Search inside it with `Ctrl+F`.
