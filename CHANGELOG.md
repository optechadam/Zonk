# What's new in Zonk

The changes in each version, newest first, in words for the people who use and teach with Zonk.

## Not released yet

### Your own lessons

- **Pathways.** A teacher can add lessons of their own: Markdown notes in a folder, one folder for each tab, such as an Obsidian vault. Copy the folder, or a zip of it, into `zonk/pathways/` on the SD card. Students choose it at the top of the Lessons panel, beside the Zonk guide, and its lessons work like the guide's: block samples are drawn as blocks, bold names ring parts of the editor, and numbered steps go one at a time. Links between lessons and pictures work too.
- **The lessons page** opens a pathway's lessons as well, and keeps the pathway, tab and lesson in its address.
- **`zonk lessons check`** reads a pathway with the same rules as the Pi and lists each problem with its file and line, so it can be fixed before it goes on the card.
- **`zonk-lessons`** does the same on a teacher's own computer. Each release has it for Windows, macOS and Linux, on x86_64 and Arm.
- **An example pathway**, a club week, in `pathways/example`, and a section on writing your own in the teacher guide.

### Lists and for loops

- **Lists.** A variable can now hold a list of numbers, a list of strings or a list of booleans. Make one with **New variable**, and find the list blocks in the new **Lists** drawer. A block that gives a list has its own shape, with cut corners.
- **The for loop.** "for (variable) in (list)" runs its blocks once for each item, with the variable set to that item. It has two spaces: drop a variable's block in the first and a list in the second, and the list sets which type of variable fits. "numbers from 0 to 19" counts, with the last number included, and "+ by" counts in steps. It replaces counting with "set", "repeat while" and "change by".
- **Blocks for lists:** add, item, replace, delete, delete all, length, is empty? and contains. Under "More with lists": join two lists, remove, insert, position of, last item and random item. Under "Strings and lists": split, join with and letters of, with "letter of" beside the string blocks in Operators. Under "Number lists and order": sum, average, smallest, largest, sort and reverse.
- **Positions count from 0,** as the LEDs on the ring do. A position that isn't there, a value that isn't found or a list past 1,000 items stops that stack with a message that says what happened and what to try.
- **A copy is a copy.** Setting one list variable to another, or giving a list to a function, makes a copy. Changing one never changes the other.
- **Functions** can take a list as an input and give one back. Pick "list" for the type, then what it holds, as for a variable.
- **The debugger** shows every list with its items and their positions, and marks the item a block just read or changed.
- **Two new lessons** in the user guide, "Count with for" and "Keep a list", and a section on lists in the teacher guide.

A project that uses lists or "for" can't be opened by an older Zonk, which says the project was made with a newer one. Projects without them open as before. Update every Pi before a class shares projects.

### The editor

- **See all your blocks.** The button above **+** and **−** now fits every block on the screen, instead of only going back to the starting size. A small project still goes back to the size it started at.

## Earlier versions

Versions up to 0.4.0 have their notes on the [releases page](https://github.com/optechadam/Zonk/releases).
