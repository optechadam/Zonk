# Pathways

Status: agreed on 2026-12-24 (#306), and built in the Pathways milestone, tracked in #316. The teacher guide says how to write, check and load one, and `pathways/example` is an example to copy.

A pathway is a teacher's own set of lessons, in tabs, such as one tab for each day of a club. Students choose it in the Lessons panel beside the Zonk guide, the user guide's lessons that come with Zonk. Its lessons work the way the guide's do: block samples show as blocks, bold names of parts put a ring around them, and numbered steps can be gone through one at a time.

## The format: an Obsidian vault

A pathway is a folder of Markdown notes, the way [Obsidian](https://obsidian.md) keeps a vault, so a teacher can write it in Obsidian, or any other Markdown editor, and see it laid out as students will. To share it, they zip the vault.

```text
My club week.zip
  Pathway.md             about the pathway
  1 Day one/             a tab
    1 Lights.md          a lesson
    2 Buttons.md         a lesson
    3 Doorbell project.md
  2 Day two/             another tab
    1 Loops.md
    2 Alarm project.md
  attachments/           pictures and starter projects, anywhere in the vault
    doorbell.png
  .obsidian/             Obsidian's own settings, never read
```

- **Pathway.md**, at the top of the vault, says what the pathway is. Its properties, Obsidian's front matter, give its `title` and `author`, and may give its `license`, the oldest Zonk it works with as `zonk`, such as `"0.5"`, and the IDs of the modules it needs as `modules`, such as `[buzzer, led_button]`. Its text is shown above the first tab.
- **The `zonk` property** takes one to three plain numbers with dots between them, such as `"1"`, `"0.5"` or `"1.0.2"`; anything else, such as `"1.0.0-rc.1"`, is a problem, with its line. A test build of Zonk counts as its numbers, so Zonk 1.0.0-rc.1 counts as 1.0.0 and reads a pathway that wants `"1.0"`.
- **Each folder at the top is a tab**, and each note in it is one lesson. A tab can have as many lessons as it needs, and a pathway as many tabs. Folders inside a tab's folder are only for keeping files tidy, such as pictures; their notes aren't lessons.
- **Order and names.** A number at the start of a folder's or note's name sets the order, and isn't shown: `2 Day two` is the second tab, called "Day two". `01-Lights` and `1. Lights` work too. Without numbers, the order is alphabetical. A `title` property on a note gives it another name in the list than its file name.
- **A tab's own words.** A note with the same name as its folder, as Obsidian's folder notes do, such as `1 Day one/Day one.md`, isn't a lesson: its text is shown at the top of the tab, such as what the day is about.
- **The zip.** Zipping the vault's folder puts the vault inside one folder in the zip. When everything in a zip is inside one folder, that folder is the vault.

### Pictures

A lesson can show PNG, JPEG and SVG pictures. `![[doorbell.png]]` finds the picture by its name anywhere in the vault, as Obsidian does, so Obsidian's setting for where attachments go doesn't matter; if two pictures have that name, the one nearest the note wins, as in Obsidian. `![...](path)` takes a path from the note's folder. A picture is shown as wide as the lesson at most. An SVG is only ever shown as an image, never put in the page, so it can't run anything. A picture that isn't in the vault is a problem, with its file and line.

### Starter projects

A lesson can bring blocks to start from. Put a saved project in the vault as a `.json` file, and name it in the lesson's properties:

```markdown
---
starter: Doorbell.json
---
```

- The lesson gets a **Start from this project** button. Pressing it makes a new project from those blocks, named after the lesson, and opens it. It is always a new project, so it never changes one a student already has, and pressing it again makes another, with a number after its name.
- The file is found by its name anywhere in the vault, as pictures are, or by its path. The `.json` can be left off.
- To make the file, build the project in Zonk, choose it in the list of projects and press **Save to a file**.
- The file is a project as Zonk saves it, with its blocks under `workspace`, or only the blocks, as the editor sends them.
- A starter project that isn't in the vault, or isn't a saved project, doesn't stop the pathway: the lesson has no button, and the status page and `zonk lessons check` say which note and line named it.

### What a lesson can use

| Written | In Zonk |
|---|---|
| Markdown, as in `docs/user-guide.md`: headings, lists, **bold**, *italics*, tables, quotes and `code` | The same, as in the guide's lessons |
| A ```` ```zonk ```` block sample, written as in the guide | Blocks, in this Pi's words. A sample this Pi can't read stays text. A ```` ```text ```` block stays an ordinary code block |
| The bold name of a part of the editor, such as **ZONK!** | A button that rings that part |
| A numbered list | Steps with **Show me step by step** |
| `[[Loops]]`, `[[Loops\|the loops lesson]]` or `[[Loops#Repeat]]` | A link that opens that lesson. A link to a note that isn't a lesson is shown as its words |
| A callout, such as `> [!tip] Remember` | A box with its title |
| A folded callout, `> [!hint]- Stuck?` | A hint that stays closed until pressed, so a student gets a nudge before the answer |
| `![[doorbell.png]]`, or `![A doorbell](attachments/doorbell.png)` | The picture. Words in the brackets, or after a `\|` in `![[doorbell.png\|A doorbell]]`, describe it for screen readers |
| `[words](https://example.org)` | A link that says it needs the internet |
| Properties, such as `tags` | Not shown, and only the ones above mean anything |

Anything else Obsidian or its plugins add, such as Dataview queries, canvases and embedded notes, is shown as text, the way HTML is. Nothing in a pathway can run a script.

## Loading a pathway

- The teacher copies the `.zip`, or the vault's folder as it is, into `zonk/pathways/` on the SD card's boot partition, beside `settings.toml`. The pathway's ID is its file or folder name, without `.zip`.
- Zonk reads pathways when it starts, so restart the Pi after copying one. Replacing the file updates the pathway, and deleting it removes it.
- Students can't change or delete a pathway from the editor.

## Limits

- A zip is at most 20 MB, and what it holds at most 50 MB, in at most 500 files. A folder has the same limits.
- Only `.md` notes, `.png`, `.jpg`, `.jpeg` and `.svg` pictures and `.json` starter projects are read. A starter project is at most 1 MB, like any project. Everything else is left out, including `.obsidian/`, `.trash/`, `.canvas` files, other hidden files and the `__MACOSX` folder that a Mac puts in zips it makes.
- A zip is read in memory and never unpacked onto the card. A name that climbs out of the vault, such as `../settings.toml`, or starts at the root, and links in a folder, are refused.

## Problems

A pathway that can't be read is left out of the list, and the status page says why, with the file and the line, in words a teacher can act on, such as "1 Day one/2 Buttons.md, line 12: the link [[Loop]] goes to no lesson". These make a pathway unreadable:

- No `Pathway.md`, or one without a `title`
- No tab, or a tab with no lessons
- A pathway for a newer Zonk than the Pi's
- Too big, or a name that climbs out of the vault

A sample that this Pi's blocks can't read, such as one for a module the Pi hasn't got, doesn't stop the pathway: it stays text, as in the guide, and the status page says which file and line.

## In the editor

- With no pathways, the Lessons panel looks as it does now.
- With pathways, a list at the top of the panel chooses the Zonk guide or a pathway by its title. The chosen pathway's tabs are below it, and the chosen tab's lessons below them. The list says when a pathway needs a module the Pi hasn't got.
- The browser keeps the chosen pathway, tab and lesson. One that has gone since falls back to the Zonk guide.
- The lessons page has the same list and tabs. A lesson's address names its pathway, tab and lesson, such as `/lessons#my-club-week/day-two/loops`, made from their names as GitHub makes heading links. The guide's addresses stay as they are.

## Checking a pathway

`zonk lessons check <zip or folder>` reads a pathway on the teacher's own computer, without a Pi, with the same rules and limits, and checks its samples against the built-in modules and any module files given with `--modules <folder>`. It prints each problem with the file and line, and says which samples would stay text and why. A module file given with `--modules` that can't be read is a problem too. With nothing wrong it says how many tabs and lessons it found; otherwise it ends with how many problems there are, and fails, so a script can use it.

## How it's built

- `zonk` finds the pathways folder on the SD card. `zonk-pathways` opens each zip or folder in it and applies the limits, giving each pathway as its notes, by path and text, its pictures, by path and bytes, and its starter projects, by path and text. None of that needs a Pi or the web server, so `zonk lessons check` and `zonk-lessons check` use the same code. The zip reader is a Rust crate that reads deflated zips only, checked with `just deny`.
- `zonk-pathways` turns a pathway's notes into tabs of lessons with the same markdown walk that reads the guide, so a pathway gets every lesson feature the guide has. `zonk-web` reads each pathway once at start and serves them at `GET /api/pathways` and `GET /api/pathways/{id}`, each picture at `GET /api/pathways/{id}/pictures/{path}`, sandboxed so an SVG can never run anything, and the blocks of each starter project at `GET /api/pathways/{id}/projects/{path}`. A lesson with a starter project has its address as `starter`, and the page makes the project with `POST /api/projects`, as it makes any new project. Properties are read by a small reader of what Obsidian writes: `name: value`, quoted values, `[a, b]` and lists of `- item`, so no YAML library is needed.
- The pages show the list and tabs. They need no change for a new kind of lesson content, because the server sends each lesson as HTML, as it does for the guide.

## Later

- Marking a lesson as a concept or a project, with `kind: project`, and checking a project against the teacher's solution with **Check my work**.
- Loading a pathway from the status page as well as the SD card.
- Sending a pathway to every Pi in a class from the class server.

## Decided

- Pathways live in `zonk/pathways/` on the boot partition, `/boot/firmware/zonk/pathways/` on the Pi, beside `settings.toml` and the teacher's module files, not in `/etc/zonk`. A teacher adds one from any computer with a card reader, or with `sudo cp` on the Pi.
- The Zonk guide is always first in the list, and a pathway can't hide it.
- A pathway's tabs are in order, but the order is only a suggestion: every tab is open from the start. Kids skip ahead, and that's fine.
- Pictures are in the first version that students see, #314, before the list and tabs in the editor.
- The example pathway, #313, is CC BY-SA 4.0, like the guides.
