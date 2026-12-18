# Types

How Zonk gives every value a type, and why. The blocks themselves are in [blocks.md](blocks.md), and how Zonk is built is in [architecture.md](architecture.md).

Status: first draft, for review. Nothing here is built yet. **Decided** marks what has been agreed. **Suggested** marks a proposal that still needs a yes.

## Why

Today any value fits almost anywhere, and Zonk changes it without a word. Text that isn't a number counts as 0, so a mistake gives a wrong answer instead of a message. That hides something students should learn to see.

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
- **Suggested:** the text type is called **string**, its real name in nearly every language, to match number and boolean. The first time a student meets it, the editor and the guide say "A string is text: letters, digits, spaces and symbols in a row." The other choice is to call it text, which is plainer but different from what students will see later.
- **Decided:** the shapes come from Blockly's zelos look, which already picks round for numbers, square for strings and six-sided for booleans. Shape and words tell types apart, never color alone.
- `"42"` in quotes is a string, not a number. Turning one into the other always takes a block, so students see it happen.

## Variables

- **Make a variable** asks for the name and the type. Number is already picked, so a beginner can just press OK. **Decided.**
- **Decided:** the name starts filled in with a short name for the type, which the student can keep or change. **Suggested:** `num`, `str` and `bool`, the short names programmers use, with a number added when one is taken: `num`, `num2`, `num3`.
- A new variable starts at 0, an empty string, or false, each time the project runs.
- A variable's type never changes. Its set and read blocks have the type's shape, so a string variable only takes strings.
- Renaming a variable keeps its type. Changing a variable's type isn't possible. Students make a new one instead, so nothing changes under their blocks without them seeing it.
- Tapping a variable or a value shows its type.

## Which blocks take which types

Every block gets its types. **Suggested** for the whole table.

| Block | Takes | Gives |
|---|---|---|
| + − × ÷, remainder, round, random number | numbers | number |
| < > | two numbers, or two strings | boolean |
| = ≠ | two values of the same type | boolean |
| and, or, not | booleans | boolean |
| true, false | nothing | boolean |
| string + string | two strings | string, the two joined |
| string × number | a string and a number | string, repeated |
| (string) contains (string) | two strings | boolean |
| length of (string) | a string | number |
| (string) in lowercase | a string | string |
| write [ ] in the log | any type | nothing |
| if, repeat until, wait until | a boolean | nothing |
| repeat [ ] times, wait [ ] seconds, play note for [ ] seconds, start tone [ ] Hz, set tempo | a number | nothing |
| show [ ] on line [ ] (LCD, later) | any type, and a number for the line | nothing |
| distance, timer, light level and other readings | nothing | number |
| button pressed?, motion seen? and other on-or-off readings | nothing | boolean |

Sockets, notes, tunes and messages stay as lists to pick from, not values.

### Comparing

- **Decided:** = compares strings too.
- **Decided:** "contains" checks whether one string is inside another: `"butterfly" contains "fly"` is true.
- **Suggested:** < and > compare strings in dictionary order, as Python does, so `"apple" < "banana"` is true.
- **Suggested:** comparing strings is exact, so `"Yes" = "yes"` is false, as in Python and nearly every language. "(string) in lowercase" lets students compare without capitals: `(answer) in lowercase = "yes"`. Today Zonk ignores capitals when it compares, so this is a change for the better that students should hear about.
- = with two different types doesn't snap together: `5 = "5"` can't be built. Students turn one into the other first.

### Math with strings

**Decided:** strings can be added and multiplied, as in Python.

- `"ice" + "cream"` gives `"icecream"`. This is the join block, under its real name.
- `"ha" × 3` gives `"hahaha"`. A fraction is rounded down, and 0 or less gives an empty string.
- **Suggested:** these are their own blocks, with the string shape, under "Strings" in the Math drawer. One + block that changes shape depending on what's put in it would be harder for Blockly and harder to read. The symbol is the same, so students still learn that + joins strings.
- `"ice" + 5` can't be built, as in Python. Students write `"ice" + (5 as a string)`.
- **Suggested:** a string can be at most 10,000 letters long. Making a longer one stops the script with a message, so `"ha" × 1000000000` can't fill the Pi's memory.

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
- **Decided:** a separate block sets how many decimal places a number gets. **Suggested:** it's called "format", the real word in Python and other languages, and takes the number of places as a value. It rounds the way students learn in school, so 2.675 to 2 places gives `"2.68"`. That's the same idea as a format specifier such as `%.2f` in C or `{:.2f}` in Python, with the number of places as its own input instead of letters to remember.
- **Suggested:** "as a string" with no format writes the number the way Python does: the shortest form that reads back as the same number. Whole numbers have no `.0`. So `1 ÷ 3` gives `"0.3333333333333333"`, and `0.1 + 0.2` gives `"0.30000000000000004"`. That last one is a real lesson about how computers store decimals, and "format" is the fix. "write in the log" writes numbers the same way.
- What a block gives back when it can't give anything, such as reading a sensor that isn't plugged in, doesn't change: the script stops with a message that names the socket.

## Drawers

**Decided:** with booleans of their own, the Math drawer splits in two: Math and Logic. The string blocks stay in Math, under a "Strings" label inside the drawer, so students still see which blocks are for strings.

| Drawer | Blocks |
|---|---|
| Math | + − × ÷, remainder, round, random number, number as a string, format |
| Math, under "Strings" | string + string, string × number, contains, length, in lowercase, as a number, is it a number? |
| Logic | true, false, < = ≠ >, and, or, not, boolean as a string |

The Logic drawer needs one new block color in the brand's `tokens.json`. Its generator, `brand/build-tokens.mjs`, needs Node, which Zonk doesn't use, so the generator gets ported to Rust first, as the brand rules say. The color may not be pink or purple, needs dark or white words that pass the contrast check, and has to stay clearly apart from Math's dark green and the gunmetal of the under the hood blocks.

## Projects saved before types

**Decided:** projects made before types still open, and nothing in them is changed without the student seeing it.

- Every variable in an old project becomes a number, because nothing could make a real string before.
- Before Blockly opens an old project, Zonk upgrades the saved file to the new blocks, such as "join" to string +. A block that no longer fits where it was, such as a string in a math block, is moved just beside its old place and marked with a note saying why. The project can't run until it's fixed, and the note says how.
- The damage check that protects projects from being saved half-loaded knows about this upgrade, so it doesn't call an upgraded project damaged.
- A project saved with types can't be opened by an older Zonk. It says the project was made with a newer Zonk, as it does today.

## Checking

- The editor doesn't let a block of the wrong type snap in. Trying says why, such as "This needs a number, and that's a string." **Decided.**
- Zonk checks the types again before it runs a project, in case the file was changed by hand or by an older editor. A mistake stops the project before anything runs and marks the block.
- Messages follow Zonk's rules: what happened, then what to try, in a 10 to 12 year old's words.

## Functions, later

Functions come after types and breakpoints. Types settle how they'll work. **Decided** in the plan for functions:

- A function's inputs each have a type, or there are none.
- **Decided:** a function says what it gives back when it's made: nothing, a number, a string or a boolean. Nothing is already picked. Its block gets the matching shape at once, so it fits where it should before its blocks are even built.
- Zonk doesn't work out the type from the blocks inside, by design. A shape that changed whenever the inside changed would be confusing. Choosing it up front is also what typed languages ask.
- "return (value)" only takes a value of the function's type. A function that should give something back, but can reach its end without a return, is caught when ZONK! is pressed.

## The guides

The user guide and teacher guide teach variables and blocks today without types, so parts of them get rewritten. **Suggested** order for teaching:

1. Shapes first, without the word type: "Round blocks are numbers. They only fit in round holes."
2. Then the names, once students have seen the shapes: number, string and boolean, with what each means.
3. Then turning one into another, with an activity: a doorbell that counts presses and shows "Pressed 3 times" by joining a string and a number.
4. A "find the mistake" activity: blocks that don't fit, and the message that says why.

**Decided:** the teacher guide gets a short section on why Zonk has types, next to "If your students know Scratch", for teachers who know Scratch.

## Not in the first version

- Lists, and other types made of several values.
- Whole numbers and decimals as separate types.
- Changing the type of a variable that exists.
- Converting a string such as `"true"` into a boolean.

## Open questions

1. String or text as the type's name?
2. `num`, `str` and `bool` as the names new variables start with?
3. String + and × as their own blocks?
4. Exact comparison of strings, with "in lowercase" to ignore capitals?
5. The longest string: 10,000 letters?
6. Numbers written the way Python writes them, with "format" for a set number of decimal places?

## Done when

- [ ] This document is agreed
- [ ] Every block has its types, and the engine no longer changes values by itself
- [ ] The engine, the page and the module files have tests for each type, each conversion, blocks that don't fit, and old projects that are upgraded
- [ ] The user's own saved projects from the Pi open, upgraded, with nothing lost
- [ ] The guides and `blocks.md` are updated
