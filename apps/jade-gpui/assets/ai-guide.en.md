# About this folder (format guide for AI)

This folder holds notes that are opened in **Jade** (a knowledge note app for Windows). When you create or edit notes, follow the rules below. Then the notes display, search, and link correctly when a person opens them in Jade.

## File rules

- **One note per file.** Use the `.md` extension, UTF-8 encoding (no BOM), and LF line endings.
- **The file name is the note’s title** (the part before the extension). The body doesn’t need a `# heading` with the same text as the title. You may write one, but Jade shows it faint. The body can start with plain text or a `## heading`.
- File names can’t contain `\ / : * ? " < > |` and can’t end with `.`. Don’t create names in the same folder that differ only in uppercase and lowercase. Non-ASCII characters, full-width brackets, and spaces are fine.
- **Organize notes in folders.** Subfolders can be nested to any depth. Follow the folder structure that already exists.
- Jade doesn’t read these (they aren’t treated as notes): names that start with `.`, `node_modules`, `images` folders, and files over 5 MB.
- When you rewrite an existing note, don’t remove the frontmatter (the `---` … `---` block at the top). Keep it exactly as it is written.

## Frontmatter (optional)

```markdown
---
tags: [infra, db/postgres]
created: 2026-01-15
---
```

- `tags` become tags. Write them in the `[a, b]` form.
- You may add any other fields (such as `created`). Jade keeps them as they are. Write dates as `2026-01-15`.

## Writing the body

GitHub Flavored Markdown (GFM) with the extensions below. Write each example exactly with the marks shown here.

- **Headings**: `## Heading`. `#` must be followed by a space (`#word` is a tag).
- **Links to other notes**: `[[Note name]]`, `[[Note name#Heading]]`, `[[Note name|Display text]]`. The note name is the file name without the extension. You may link to notes that don’t exist yet (Jade shows them faint and creates them on click). To add display text inside a table cell, put one backslash before the vertical bar so it doesn’t split the column: `[[Note name\|Display text]]`. Don’t add the backslash outside tables.
- **Web links**: `[Display text](https://example.com)`, or the URL as is.
- **Links to files**: `[estimate.xlsx](<file:///D:/docs/estimate.xlsx>)`, or `D:\docs\estimate.xlsx` as is. Wrap paths that contain spaces in `<…>`.
- **Tags**: `#howto`, `#infra/db`. Write them at the start of a line, or after a space, bracket, or punctuation. Use `/` for nesting.
- **Checklists**: `- [ ] To do`, `- [x] Done`.
- **Code**: Wrap it in lines of 3 backticks, and put a language name (`sql`, `bash`, `powershell`, `json`, and so on) after the opening backticks for syntax colors.
- **Tables**: GFM tables. To write a vertical bar character inside a cell, put one backslash before it: `\|`. Like the body, cells can contain `[[links]]`, `#tags`, math, images, and footnotes. Write an image width with `\|`, like `![Description\|300](images/arch.png)`.
- **Callouts**: `> [!NOTE] Title` on the first line, then `> Body` on the following lines. Types are `NOTE`, `TIP`, `IMPORTANT`, `WARNING`, and `DANGER`. Put `-` right after the type (`> [!NOTE]- Title`) to fold the body when the note opens (use it for long logs and extra details). With `+`, it can be folded and starts unfolded.
- **Diagrams**: A code block with the language name `mermaid`. Write Mermaid syntax inside as is.
- **Math**: `$formula$` inline, or lines with only `$$` above and below for a block. Use LaTeX (KaTeX) syntax.
- **Footnotes**: `[^1]` in the text, and `[^1]: Description` at the start of any line.
- **Images**: `![Description](images/arch.png)`. To set the display width (px), write `![Description|300](images/arch.png)`. Put image files in the `images/` folder next to the note. File names may use non-ASCII characters (`images/diagram.png`) but no spaces (a name with spaces isn’t a Markdown image).
- **Folding**: Only the following form folds in Jade. Write it from the start of a line, with no blank lines from `<details>` to `</details>`. Write the content in HTML too (lists as `<ul><li>…</li></ul>`, bold as `<b>…</b>`).

```html
<details><summary>Title</summary>
<ul><li>Step 1</li><li><b>Point to watch</b></li></ul>
</details>
```

- Don’t put blank lines or Markdown (`- item`, `**bold**`) inside a folded block. The form often used on GitHub, a blank line after `<summary>` and Markdown inside, shows in Jade with the tags as text and doesn’t fold. For long content, divide it with `## headings` instead of folding it.
- Don’t use `<script>`, `<style>`, `style` attributes, `on…` attributes, `<form>`, `<iframe>`, `<input>`, `<button>`, and similar HTML. Jade removes them.

### What isn’t a tag

- `#` in code, numbers only (`#1`), and color codes (3-, 4-, 6-, or 8-digit hex values such as `#fff` and `#1e1e1e`).
- Words of 3, 4, 6, or 8 characters made only of 0–9 and a–f, such as `#cafe`, `#bad`, and `#face`, are also treated as color codes and aren’t tags. Put tags with names like these in the frontmatter `tags`.

### What isn’t math

- A `$` with a space right after the opening one or right before the closing one, or with a letter or digit right after the closing one (“$5 and $10” and “$HOME and $PATH” aren’t math).
- To write `$` as is, write `\$`.

## Jade-specific syntax

### Copy with variables

Write `{{name}}` in a code block or table, and Jade asks for the value when the text is copied. Use it for commands in procedures.

```bash
ssh {{user=admin}}@{{host}} -p {{port:22,2222}}
```

- `{{name}}` for input, `{{name=default}}` with a default value, `{{name:A|B|C}}` for options (`{{name:A,B,C}}` inside a table). All of them also work inside table cells.
- Names use letters, digits, `_`, and `-` (non-ASCII letters are fine). Text with spaces or dots (template syntax such as `{{ .Values.x }}`) isn’t a variable and stays as is.

### Secrets

On a `key: value` line or in a table, when the key is `password`, `pass`, `pwd`, `token`, `secret`, `api key`, `private key`, `credential`, `パスワード`, `トークン`, `シークレット`, `秘密鍵`, or similar, Jade shows the value masked (●●●).

- The file still stores it as plain text. **Never write real passwords or keys into notes on your own.**
- If you make the value a variable such as `{{password}}`, no value stays in the file, and it can be entered when copying in Jade.

## Recommendations for new notes

- One topic per note. When a note grows long, split it and connect the parts with `[[links]]`.
- Use the tags that existing notes already use (frontmatter `tags` and `#tags` in the body). If none fits, you may create a new one. Don’t add too many tags for states (such as `#todo` and `#to-check`).
- For procedures, use numbered lists and code blocks. For settings and connection details, use a 2-column table (item and value). Both are easy to read and copy in Jade.
- When you create a new note, don’t overwrite an existing note with the same name.
