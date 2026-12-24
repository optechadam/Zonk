# Types

How Zonk gives every value a type, and why. The blocks themselves are in [blocks.md](blocks.md), and how Zonk is built is in [architecture.md](architecture.md).

Status: built. Everything here was agreed, apart from the plan for functions, which come later.

## Why

Before types, any value fitted almost anywhere, and Zonk changed it without a word. Text that wasn't a number counted as 0, so a mistake gave a wrong answer instead of a message. That hid something students should learn to see.

With types, every value has a kind that never changes, and each kind has its own block shape. A block of the wrong type doesn't snap in, so most mistakes can't be made at all. Students who learn this way also find untyped languages easy later. Going the other way is harder.

Zonk gets types before its first release, because adding them once people have saved projects would break some of those projects. **Decided.**

## The three types

| Type | Holds | Block shape | Examples |
|---|---|---|---|
| number | Any number, whole or with decimals | Round ends | `7`, `-2.5`, distance, timer |
| string | Text: letters, digits, spaces and symbols in a row | Square ends | `"hello"`, `"D5"`, `"42"` |
| boolean | `true` or `false` | Pointed, six-sided ends | `button pressed?`, `distance < 20` |

- **Decided:** one number type. Whole numbers and decimals aren't different types.
- **Decided:** the true-or-false type is called boolean, its real name.
- **Decided:** the text type is called **string**, its real name in nearly every language, to match number and boolean. The editor and the guide say "A string is text: letters, digits, spaces and symbols in a row."

- **Decided:** the shapes come from Blockly's zelos look, which already picks round for numbers, square for strings and six-sided for booleans. Shape and words tell types apart, never color alone.
- A list of any of the three has a fourth shape, a box with its corners cut off, which Zonk's own renderer draws. See [lists](lists.md).
- `"42"` in quotes is a string, not a number. Turning one into the other always takes a block, so students see it happen.

## Variables

- **Make a variable** asks for the name and the type. Number is already picked, so a beginner can just press OK. **Decided.**
- **Decided:** the name starts filled in with a short name for the type, which the student can keep or change. **Decided:** `num`, `str` and `bool`, the short names programmers use, with a number added when one is taken: `num`, `num2`, `num3`.
- A new variable starts at 0, an empty string, or false, each time the project runs.
- A variable's type never changes. Its set and read blocks have the type's shape, so a string variable only takes strings.
- Renaming a variable keeps its type. Changing a variable's type isn't possible. Students make a new one instead, so nothing changes under their blocks without them seeing it.
- Pointing at a variable's block shows its type.

## Which blocks take which types

Every block has its types. **Decided.**

| Block | Takes | Gives |
|---|---|---|
| + − × ÷, remainder, whole part, round, random number | numbers | number |
| < ≤ ≥ > | two numbers, or two strings | boolean |
| = ≠ | two values of the same type | boolean |
| and, or, not | booleans | boolean |
| true, false | nothing | boolean |
| string + string | two strings | string, the two joined |
| string × number | a string and a number | string, repeated |
| (string) contains (string) | two strings | boolean |
| length of (string) | a string | number |
| (string) in lowercase | a string | string |
| print [ ], log [ ] | any type | nothing |
| if, repeat while or until, wait until | a boolean | nothing |
| switch | a number or a string, and a case of the same type typed into each case | nothing |
| repeat [ ] times, wait [ ] seconds, play note for [ ] seconds, start tone [ ] Hz, set tempo | a number | nothing |
| show [ ] on line [ ] (LCD, later) | any type, and a number for the line | nothing |
| distance, timer, light level and other readings | nothing | number |
| button pressed?, motion seen? and other on-or-off readings | nothing | boolean |

Sockets, notes, tunes and messages stay as lists to pick from, not values.

### Comparing

- **Decided:** = compares strings too.
- **Decided:** "contains" checks whether one string is inside another: `"butterfly" contains "fly"` is true.
- **Decided:** ≤ ("at most") and ≥ ("at least") are there too, as in Python, where they're written `<=` and `>=`.
- **Decided:** <, ≤, ≥ and > compare strings by their letters' codes, as Python does, so `"apple" < "banana"` is true. Every capital comes before every small letter, so `"Zebra" < "apple"` is true too.
- **Decided:** comparing strings is exact, so `"Yes" = "yes"` is false, as in Python and nearly every language. "(string) in lowercase" lets students compare without capitals: `(answer) in lowercase = "yes"`. Zonk ignored capitals before types, so students who used it then should hear about this.
- <, ≤, ≥ and > don't take booleans. = and ≠ do.
- = with two different types doesn't snap together: `5 = "5"` can't be built. Students turn one into the other first.

### Math with strings

**Decided:** strings can be added and multiplied, as in Python.

- `"ice" + "cream"` gives `"icecream"`. This is the join block, under its real name.
- `"ha" × 3` gives `"hahaha"`. A fraction is rounded down, and 0 or less gives an empty string.
- **Decided:** these are their own blocks, with the string shape, under "Strings" in the Operators drawer. One + block that changes shape depending on what's put in it would be harder for Blockly and harder to read. The symbol is the same, so students still learn that + joins strings.
- `"ice" + 5` can't be built, as in Python. Students write `"ice" + (5 as a string)`.
- **Decided:** a string can be at most 10,000 letters long. Making a longer one stops the script with a message, so `"ha" × 1000000000` can't fill the Pi's memory.

## Turning one type into another

Nothing is ever turned into another type without a block. **Decided.**

| Block | Gives | Example |
|---|---|---|
| (string) as a number | number | `"42" as a number` gives 42 |
| is (string) a number? | boolean | `is "4x" a number?` gives false |
| (number) as a string | string | `3 as a string` gives `"3"` |
| format (number) with (2) decimal places | string | `format 3.14159 with 2 decimal places` gives `"3.14"` |
| (boolean) as a string | string | `true as a string` gives `"true"` |

- "as a number" with a string that isn't a number stops that script and says which string it was: I can't turn "4x" into a number. Use "is it a number?" to check first. It never turns into 0. **Decided.**
- "as a number" accepts what students would type: `42`, `-2.5`, `.5`, `1e3`, and spaces around it. Commas, such as `1,000`, aren't numbers.
- **Decided:** a separate block sets how many decimal places a number gets. It's called "format", the real word in Python and other languages, and takes the number of places as a value, from 0 to 10. It rounds the way students learn in school, so 2.675 to 2 places gives `"2.68"`. That's the same idea as a format specifier such as `%.2f` in C or `{:.2f}` in Python, with the number of places as its own input instead of letters to remember.
- **Decided:** "as a string" with no format writes the number the way Python does: the shortest form that reads back as the same number. Whole numbers have no `.0`. So `1 ÷ 3` gives `"0.3333333333333333"`, and `0.1 + 0.2` gives `"0.30000000000000004"`. That last one is a real lesson about how computers store decimals, and "format" is the fix. "print" and "log" write numbers the same way.
- What a block gives back when it can't give anything, such as reading a sensor that isn't plugged in, doesn't change: the script stops with a message that names the socket.

## Drawers

**Decided:** with booleans of their own, the Math drawer splits in two: Operators and Logic. Operators is the real name, and Scratch's. The string blocks that work like math stay in Operators, under a "Strings" label inside the drawer. The string blocks that give true or false go in Logic with the others.

| Drawer | Blocks |
|---|---|
| Operators | + − × ÷, remainder, whole part, round, random number, number as a string, format |
| Operators, under "Strings" | string + string, string × number, length, in lowercase, as a number |
| Logic | true, false, < ≤ = ≠ ≥ >, and, or, not, contains, is it a number?, boolean as a string |

The Logic drawer has its own block color, sky blue `#6cc0f5` with dark words, in the brand's `tokens.json`. The brand files were made by a Node script, which Zonk doesn't use, so that script was ported to Rust first, as the brand rules say: `just tokens` runs it.

## Projects saved before types

**Decided:** projects made before types still open, and nothing in them is changed without the student seeing it.

- Every variable in an old project becomes a number, because nothing could make a real string before.
- Before Blockly opens an old project, Zonk upgrades the saved file. A block that no longer fits where it was, such as a boolean in a math block, is moved just beside its old place and marked with a note saying why. Its old space is left empty, and the project can't run until it's filled. A notice tells the student this happened.
- The damage check that protects projects from being saved half-loaded knows about this upgrade, so it doesn't call an upgraded project damaged.
- A project saved with types can't be opened by an older Zonk. It says the project was made with a newer Zonk, as it does today.

## Checking

- The editor doesn't let a block of the wrong type snap in. Dropping one close by says why, such as "That space needs a number, and this block gives a string." **Decided.**
- Zonk checks the types again before it runs a project, in case the file was changed by hand or by an older editor. A mistake stops the project before anything runs and marks the block.
- Messages follow Zonk's rules: what happened, then what to try, in a 10 to 12 year old's words.

## Functions

Functions are built; [functions.md](functions.md) has the design. Types settle how they work:

- A function's inputs each have a type, or there are none.
- **Decided:** a function says what it gives back when it's made: nothing, a number, a string or a boolean. Nothing is already picked. Its block gets the matching shape at once, so it fits where it should before its blocks are even built.
- Zonk doesn't work out the type from the blocks inside, by design. A shape that changed whenever the inside changed would be confusing. Choosing it up front is also what typed languages ask.
- "return (value)" only takes a value of the function's type. A function that should give something back, but can reach its end without a return, is caught when ZONK! is pressed.

## The guides

The user guide and teacher guide teach types. A good order for teaching:

1. Shapes first, without the word type: "Round blocks are numbers. They only fit in round holes."
2. Then the names, once students have seen the shapes: number, string and boolean, with what each means.
3. Then turning one into another, with an activity: a doorbell that counts presses and shows "Pressed 3 times" by joining a string and a number.
4. A "find the mistake" activity: blocks that don't fit, and the message that says why.

**Decided:** the teacher guide gets a short section on why Zonk has types, next to "If your students know Scratch", for teachers who know Scratch.

## Not in the first version

- Lists. They came later, and are in [lists.md](lists.md).
- Other types made of several values.
- Whole numbers and decimals as separate types.
- Changing the type of a variable that exists.
- Converting a string such as `"true"` into a boolean.

## Done when

- [x] This document is agreed
- [x] Every block has its types, and the engine no longer changes values by itself
- [x] The engine, the page and the module files have tests for each type, each conversion, blocks that don't fit, and old projects that are upgraded
- [ ] The user's own saved projects from the Pi open, upgraded, with nothing lost
- [x] The guides and `blocks.md` are updated
