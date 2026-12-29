# Lists and the for loop

How Zonk holds several values in one variable, and how a loop goes through them. Types are in [types.md](types.md), functions in [functions.md](functions.md), the blocks themselves in [blocks.md](blocks.md), and how Zonk is built in [architecture.md](architecture.md).

Status: built. Lists and the "for" loop are in the [user guide](user-guide.md). What isn't built yet is under [Later](#later).

## Why

A project that remembers its last ten distance readings, or the steps of a memory game, needs ten variables and ten copies of every block that uses them. A list holds them all under one name. A loop that goes through a list replaces the counter, the "repeat" and the "change by" that students otherwise have to get right every time, and it is how Python, the language most of them meet next, does it.

## The list type

- **Decided:** the type is called a **list**, never an "array". It is always shown with its item type: `list of numbers`, `list of strings`, `list of booleans`.
- **Decided:** every list has one item type. Putting another type in is a mistake that Zonk shows before anything runs: *scores is a list of numbers, so it can't hold "hello". Put a number there instead.*
- **Decided:** no lists of lists in this version.
- An empty list takes its type from the variable or space it goes into.
- The check that a variable is used as one type covers the item type too: a `list of numbers` variable never takes a `list of strings`.
- **Decided:** a list block has its own shape, one for all three list types: a box with its corners cut off. The shape says "list" and the words say which. The item type is still checked: a list of strings never fits a space for a list of numbers, and dropping one close by says why.

| Type | Holds | Block shape | Examples |
|---|---|---|---|
| list of numbers | Numbers, in order | Cut corners | `[3, 1, 4]`, `numbers from 0 to 19` |
| list of strings | Strings, in order | Cut corners | `["R", "G", "B"]`, `letters of "hello"` |
| list of booleans | Booleans, in order | Cut corners | `[true, false]` |

### Counting starts at 0

**Decided:** the first item is item 0. That matches the LED ring, whose LEDs are 0 to 19, and nearly every programming language. Every block that takes a position says so in its words and its tip, such as `item [0] of (scores)`.

- There are no negative positions.
- A position that isn't a whole number, such as 1.5, is a mistake: *There's no item 1.5. Positions are whole numbers: 0, 1, 2 and so on.*

### Copies, not shared lists

**Decided:** a list is a value, like a number. `set b to (a)`, putting a list into a function, giving one back, and joining two each make an independent copy. Changing `b` never changes `a`. This differs from Python and JavaScript, where two names can share one list, and the teacher guide says so. Lists are small, so copying is fine.

### Mistakes stop the stack

**Decided:** a mistake with a list stops that stack with a message. It never gives 0, an empty value or wraps around.

| What happened | Message |
|---|---|
| A position past the end | scores has 5 items (0–4), so there's no item 7. |
| A position in an empty list | scores is empty, so there's no item 0. Add something to it first. |
| A position that isn't whole or is negative | There's no item 1.5. Positions are whole numbers: 0, 1, 2 and so on. |
| "position of" finds nothing | scores doesn't contain 9. Check with contains first. |
| "last item of", "random item of", "average of", "smallest of" or "largest of" an empty list | The list is empty, so there's no last item. Check with "is empty?" first. |
| More than 1,000 items | scores can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it. |
| A block that isn't a list, where a list goes | This space needs a list, but that block gives a number. Swap in a list. |
| A variable that isn't a list, on a block that changes a list | count is a number, not a list. Pick a list variable on this block. |
| A `by` of 0 | Counting by 0 never gets anywhere. Use a number that isn't 0. |
| "insert" at a position past the length | scores has 5 items, so a new one can go at 0 to 5, not at 7. |
| "letter of" at a position the string doesn't reach | The string has 5 letters (0–4), so there's no letter 7. |
| "letter of" at a position that isn't whole or is negative | There's no letter 1.5. Positions are whole numbers: 0, 1, 2 and so on. |
| A "for" with no variable's block in its first space, shown before anything runs | This for loop has no variable. Drop a variable block into its first space. |
| A "for" with nothing in its second space, shown before anything runs | This for loop has no list. Drop a list, or "numbers from", into its second space. |
| "sort" with a list of booleans, shown before anything runs | A list of booleans has no order, so it can't be sorted. Sort a list of numbers or strings. |

A message names the list when the block names a variable or a function's input. When the list comes from another block, it says "The list", and a list block with a wrong item says "This".

### The size cap

**Decided:** a list holds at most 1,000 items, one constant in the engine beside the longest string. Going over stops the stack with the message above, so a "forever" with an "add" inside can't fill the Pi's memory.

### Printing and comparing

- "print" and "log" write a list as `[1, 2, 3]`, and string items in quotes: `["R", "B"]`. An empty list is `[]`.
- `=` and `≠` compare two lists of the same type item by item. `<`, `≤`, `≥` and `>` don't take lists.

## Variables and functions

- **Make a variable** offers one choice, "list", after number, string and boolean. Picking it opens a second row, "A list of", with numbers, strings and booleans, and numbers picked. The starting names are `nums`, `strs` and `bools`.
- A list variable starts empty each time the project runs.
- "set (list variable) to" takes a list of its type. "change by" isn't offered for a list.
- A function's input can be a list, and a function can give one back. Both are copies, as every input is.

### Changing a list

The blocks that change a list, such as "add" and "delete item", pick a list **variable** from a menu, as "set" and "change by" do. They change that variable's own list.

**Decided for this version:** those blocks don't pick a function's input. Inside a function, a list input can be read by every block that takes a list, and replaced whole with "set (input) to". Changing one item of an input comes with the work on scope, when a function gets variables of its own.

## The for loop

**Decided:** there is one new loop, `for (variable) in (list)`, as in Python. There is no separate counting loop.

- The loop runs its blocks once for each item, in order, with the variable set to the item.
- The variable is an ordinary project variable, made first with "Make a variable". Its type must be the list's item type. The block comes out of the drawer with two empty spaces, and the student drops the variable's block into the first and a list into the second. The first space takes only a variable's block. Once a list is in, the page lets in only a variable of the type of its items, and moves out one of another type that was there already. A mismatch in a project made some other way is a mistake that Zonk shows before anything runs: *count is a number, and this is a list of strings. Use a string variable in this loop.*
- The loop walks a **snapshot** of the list taken when it starts. Adding to the list or deleting from it inside the loop changes neither how many times it runs nor the items it sees, so a loop that adds to its own list still ends.
- As in Python, the variable keeps its last value after the loop, and setting it inside the loop is allowed: the next round sets it again. If the list is empty the loop runs zero times and the variable is left as it was.
- "stop this loop" leaves it, as it leaves "repeat".
- It works under every event block, inside functions and inside other loops.

### One variable, many stacks

Variables are shared by every stack. Two stacks that loop with the same variable at the same time each set it, so each sees the other's values, and so does a loop that uses a function that loops with the same variable. Each loop still goes through its own list in order and runs the right number of times. Only the variable is shared.

**Decided:** this is accepted for now. The guides say to give each loop that can run at the same time its own variable. It is fixed when variables that belong to one function are built, with the work on scope.

### Counting

Counting is done with a block that gives a list of numbers, as Python's `range` does: `numbers from [0] to [19]`.

- **Decided:** the end is included. `numbers from 0 to 19` is 20 numbers. Python's `range(0, 20)` stops before 20; Zonk says what it means.
- With `from` greater than `to`, it counts down by 1: `numbers from 10 to 1` is 10, 9, and so on to 1.
- A "+ by" button adds `by [1]`, and a "−" takes it off. `numbers from 0 to 10 by 2` is 0, 2, 4, 6, 8, 10. The count stops at the last number that doesn't pass the end, so `from 0 to 9 by 2` ends at 8.
- `by` can be a fraction: `numbers from 0 to 1 by 0.25` is 0, 0.25, 0.5, 0.75, 1. Each number is worked out from the start, so small errors don't add up.
- A `by` that points the wrong way, such as `from 0 to 10 by -1`, is a mistake Zonk shows before anything runs when all three numbers are typed in: *Counting from 0 to 10 by -1 never gets there. Use a number above 0, or take "by" off.* When a number comes from another block, it gives an empty list.
- A `by` of 0 is always a mistake.
- `from`, `to` and `by` are worked out once, when the block runs.

**Decided:** directly in a "for" block, `numbers from … to …` is counted one number at a time and never built as a list, so a loop can count past 1,000. Anywhere else, such as `set count to (numbers from 0 to 5)`, it makes a real list, and the cap applies.

## The blocks

Block types and slots are in `BuiltIn::about` in `crates/zonk-engine/src/built_in.rs`, which the compiler and the editor both read. Each slot's name is written once, in `crates/zonk-engine/src/names.rs`.

### The core

| Block | Block type | Gives | Notes |
|---|---|---|---|
| `list of [numbers] [3] [1] [4]` | `zonk_list` | a list | One block for all three lists. Its menu, the field `TYPE`, picks what it holds: numbers, strings or booleans. Changing it retypes each space, moves out blocks of the old type and says so, and keeps what was typed for the old type in case it is picked again. "+" and "−" add and remove spaces `ITEM0`, `ITEM1` and so on. With none, it is the empty list and says "empty list of". The drawer offers it once, as a list of numbers with one space. |
| `add [x] to (list)` | `zonk_list_add` | | Adds at the end. |
| `item [0] of (list)` | `zonk_list_item` | the item type | |
| `replace item [0] of (list) with [x]` | `zonk_list_replace` | | |
| `delete item [0] of (list)` | `zonk_list_delete` | | |
| `delete all of (list)` | `zonk_list_clear` | | |
| `length of (list)` | `zonk_list_length` | a number | A twin of the string block. |
| `(list) is empty?` | `zonk_list_is_empty` | a boolean | |
| `(list) contains [x]?` | `zonk_list_contains` | a boolean | A twin of the string block. |
| `numbers from [0] to [19]`, with `by [1]` | `zonk_numbers` | a list of numbers | |
| `for (variable) in (list)` | `zonk_for` | | In the Control drawer. |

**Decided:** "length of" and "contains" get twins for lists. Blockly checks a space's type when a block is dropped, and one block whose spaces change type with what is put in them is harder to build and harder to read. The words are the same, so students still learn one idea. This is the choice made for `string + string`.

A space for an item, such as the `[x]` of "add", takes the item type of the list in the same block, and "item of" gives it. When the list changes to another item type, a block that no longer fits is pushed out beside its old place with a note, never changed.

### Working with lists

| Block | Block type | Gives | Notes |
|---|---|---|---|
| `(list) + (list)` | `zonk_list_join` | a list | Both the same list type. A new list. Its own block with the list shape, as `string + string` is. |
| `remove [x] from (list)` | `zonk_list_remove` | | Removes every match. No match is not a mistake. |
| `insert [x] at [0] of (list)` | `zonk_list_insert` | | The position can equal the length, which adds at the end. |
| `position of [x] in (list)` | `zonk_list_position` | a number | The first match. Not found is a mistake. |
| `last item of (list)` | `zonk_list_last` | the item type | An empty list is a mistake. |
| `random item of (list)` | `zonk_list_random` | the item type | An empty list is a mistake. |
| `split [text] by [","]` | `zonk_split` | a list of strings | An empty separator gives each letter, as "letters of" does. |
| `join (list) with [", "]` | `zonk_list_to_string` | a string | Any list type. Items are written as "print" writes each alone, so strings have no quotes. |
| `letters of [text]` | `zonk_letters` | a list of strings | One string for each letter, counted as "length of" counts them. |
| `letter [0] of [text]` | `zonk_letter` | a string | Counts from 0, with the same mistakes as a list. |

**Decided:** there is no list + item, and no `−` for lists. "add" and "remove" do those jobs and say what they do.

### Number-list tools

| Block | Block type | Gives | Notes |
|---|---|---|---|
| `sum of (list)` | `zonk_list_sum` | a number | Lists of numbers. An empty list gives 0. |
| `average of (list)` | `zonk_list_average` | a number | An empty list is a mistake. |
| `smallest of (list)`, `largest of (list)` | `zonk_list_smallest`, `zonk_list_largest` | a number | An empty list is a mistake. |
| `sort (list) [up/down]` | `zonk_list_sort` | a list | Lists of numbers or strings, in the order `<` gives. A new list. |
| `reverse (list)` | `zonk_list_reverse` | a list | Any list type. A new list. |

None of them changes the list it is given.

### Later

- `for (variable) at position (number variable) in (list)`, Python's `enumerate`. Until then, `for (i) in (numbers from 0 to ((length of (list)) − 1))` with `item (i) of (list)` does the job.
- Changing one item of a function's list input.

## Drawers

**Decided:** the list blocks get their own **Lists** drawer, after Variables, to start with. "for" goes in Control, after "repeat". If the drawer doesn't work well in use, its blocks move to Variables, Operators and Logic, the way the string blocks are split.

The drawer has the blocks every list project uses at the top: the list block, the core blocks and "numbers from". The rest come under three headings, as "Strings" is a heading in Operators: **More with lists**, **Strings and lists**, and **Number lists and order**. "letter of" takes and gives a string, so it is with the string blocks in Operators.

The drawer's color is `cat-lists`, a steel blue `#2a6f97` with white words, in the brand's `tokens.json`. It is told from the Sound drawer's bright blue and the Logic drawer's sky blue, and it is the same in light and dark, as every block color is.

## How it's saved

- A list variable's type is saved as `ListOfNumber`, `ListOfString` or `ListOfBoolean`, where a number variable has `Number`. A function's inputs and what it gives back use the same names. These are also the names Blockly's checks use.
- The "for" block names its variable by ID in the field `VAR`, as "set" does.
- A project with lists can't be opened by an older Zonk, which says it was made with a newer one. Nothing changes for a project with no lists.

## The debugger

- A list shows its type and its items, each with its position: 0, 1, 2 and so on. After 20 items the rest fold into a line, "and 30 more", that opens them. An empty list says it is empty.
- While stepping, the item that the last step read or changed is marked, by an outline and a word, not by color alone.
- The loop's variable is a project variable, so it is already in the list with the others and pops when it changes.
- Breakpoints, Step and slow motion work on the new blocks. A "for" pauses on every round, as "repeat" does.

### What pages see

In live updates, a list is one more kind of value: `{"type": "list_of_numbers", "value": [3, 1, 4]}`, and the same for `list_of_strings` and `list_of_booleans`. A variable or an input whose list had an item read, replaced or added by its stack's last block also carries `"touched": 2`, the item's position. It is left out otherwise: a deleted item is gone, so nothing is marked, and a list that another block made has no row to mark. An input's item is marked only while its function is still running. A full list of 1,000 items is sent whole, and the page folds it.

## Samples in the guide

Lesson samples are written as text in a ```` ```zonk ```` block and drawn as blocks. Lists read like this:

```zonk
when started
  set [scores] to [list of numbers [3] [1] [4]]
  add [5] to [scores]
  for [score] in (scores)
    print (score)
  for [i] in [numbers from [0] to [19]]
    set LED strip [PWM] LED (i) to red [0] green [0] blue [64]
```

- A variable's type comes from how it is used, as now, and that covers list types.
- A function's input and answer can be a list: `function average (readings: list of numbers) gives number`.

## Not in this version

- Lists of lists, and lists that mix types.
- A separate counting loop. "for" with `numbers from … to …` does it.
- A loop variable that belongs to its loop. It comes with the work on scope.
- list + item, and `−` for lists.
- Sharing one list between two names.

## Done when

- [ ] This document is agreed
- [x] The engine, the page and the samples have tests for every block, every mistake, the cap, copies, the snapshot, and counting up, down and by a step
- [x] The guides teach counting with "for" and keeping a list
- [ ] It has been tried on a real Pi
