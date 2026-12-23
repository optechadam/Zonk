# Functions

How students give a group of blocks a name and use it like any other block. The blocks are listed in [blocks.md](blocks.md), types are in [types.md](types.md), and how Zonk is built is in [architecture.md](architecture.md).

Status: built. Scratch has this idea as "My Blocks". Zonk teaches it under its real name.

## Why

Students copy blocks. A project that blinks a light in three places has the same four blocks three times, and a change has to be made three times. A function names those blocks once and uses them anywhere, which is how every programmer works. Inputs let one function do slightly different things, and a function that gives back a value works like the blocks Zonk already has, such as `round` or `length of`.

Functions come after types and the debugger, on purpose. Types settle what an input and an answer can be, and the debugger can show a function being called, running and returning.

## Making one

- The **Functions** drawer has a **Make a function** button. It asks for:
  - the function's **name**, such as `blink`
  - any **inputs**, each with a name and a type: number, string or boolean. A function can have no inputs at all.
  - what it **gives back**: nothing, a number, a string or a boolean. Nothing is already picked. **Decided** in [types.md](types.md).
- That puts a **function** block in the drawer, to build under, and a block that uses the function anywhere.
- **Decided:** the block that makes a function says **function**, the full word, as in JavaScript and Lua.
- Each input is drawn on the function block as a piece with its name inside, in the shape its type has everywhere else: round for a number, square for a string and six-sided for a boolean. The piece has the color and outline of the input's own block. What the function gives back comes after "gives", as a piece of its type. A function with no inputs that gives nothing back shows only its name. Written as text, as in the guide's samples, a function reads like real code: `function blink (times: number)`, and `function average (a: number, b: number) gives number`.
- Dragging a piece out to get its input's block, as some block editors do, isn't built. The Functions drawer lists the input blocks.
- Using a function is called calling it. The call block says "call" and shows each input's name next to its space: `call blink times (3)`. The word keeps a function with no inputs, such as `call main`, from looking like the label above it in the drawer, and teaches the real name.
- A function that gives something back has a call block in the shape of what it gives back, so `call average a (2) b (4)` fits anywhere a number does. Every function also has a call block that goes in a stack. For a function that gives something back, that one ignores the answer, as a program can when it only wants what a function does.
- Names follow the rules for variables: up to 40 letters, and no two functions with the same name. Two inputs of one function can't share a name.

## Inputs are passed by value

**Decided:** an input is a copy of what was put in. This is "passing by value", the way Python, JavaScript and most languages pass numbers, strings and booleans.

- Inside its function, an input works like a variable: its block gives its value, in its type's shape.
- **Decided:** a function can change its own copy. "set (times) to" and "change (times) by" work on an input inside its function. The variable that was put in doesn't change. The debugger shows both, so students can see why.
- An input exists only while its function runs, and only inside that function's blocks. Its block used anywhere else is a mistake that Zonk shows when ZONK! is pressed.
- Passing by reference, where a function can change the caller's variable, comes later with the work on scope. Sockets as inputs would be passed by reference, so they wait too. **Decided.**
- A function uses the sockets picked on its own blocks. They count toward the project's leases like any other block, but only if something uses the function.

## Giving back a value

- **return (value)** ends the function and gives the answer. Only a value of the function's type fits, and dropping another type says why, as everywhere else.
- **return** without a space ends a function that gives nothing back, early.
- A function that should give something back, but can reach its end without a return, is a mistake. Zonk finds it when ZONK! is pressed, before anything runs, and marks the function block: "average can reach its end without a return, but it should give back a number. Put a return block at its end."
- Zonk doesn't work out the type from the blocks inside. It is chosen when the function is made and never changes, as a variable's type never changes. **Decided** in [types.md](types.md).

## Changing and deleting

- Right-clicking the function block offers **Edit function**: rename it, rename inputs, add inputs and remove them. Every block that uses the function changes with it.
- An input's type and what the function gives back can't change, for the same reason a variable's type can't: nothing changes shape under a student's blocks without them seeing it. Students remove an input and add a new one instead.
- Removing an input that blocks inside the function still use asks first, and those blocks go with it.
- A function block can't be dragged to the trash while something uses the function. **Delete function** in its menu says how many blocks use it and asks first. Then they all go together, and Undo brings them all back.
- A function block that nothing uses can be deleted like any block. The function goes with it.
- A function block can't be copied or duplicated, so each function has exactly one. The blocks under it can.
- Copying a block that uses a function into another project takes the function's name and inputs along, as copying a tune does. The function block itself isn't copied, so the drawer offers it, ready to build under.

## How it runs

- The stack that uses a function waits until the function ends. Other stacks keep going.
- Two stacks can use the same function at the same time, each with its own copy of the inputs.
- A function can use other functions, and itself. Using itself is called recursion.
- **Decided:** at most 100 functions can be running inside each other in one stack. Going deeper stops that stack with a message: "Functions went more than 100 deep, so I stopped this stack. Check that each function has a way to stop using itself." Other stacks keep going, as with any mistake.
- "stop this script" inside a function stops the whole stack, not only the function.
- Like loose blocks, a function that nothing uses is ignored, even if it isn't finished. Zonk checks a function only when a stack that can run uses it.

## The debugger

- **Step** goes into a function: the next block is the function's first block.
- **Step over** runs the whole function and pauses after it, at the next block of the stack that used it.
- **Step out** runs to the end of the function, and pauses back where it was used. Outside a function it can't be pressed.
- A breakpoint inside a function pauses there, also during Step over and Step out, as in other debuggers.
- The Blocks list shows the **call stack** under each stack that is in a function: which function it is in, its inputs and their values, and which block used it, innermost first. A function inside a function shows both. Programmers call each of these a frame.
- Slow motion and trails work inside functions too.

## How it's saved

- A project keeps its functions in a list next to its variables and tunes: each has an ID, a name, its inputs with their IDs, names and types, and what it gives back. Blocks name a function and an input by ID, so renaming changes nothing else in the file.
- A project with functions can't be opened by a Zonk without them: its function blocks show as missing blocks, and are kept as they were.

## Not in the first version

- Passing by reference, and sockets as inputs.
- Variables that belong to one function. They come with the work on scope.
- Changing an input's type or what a function gives back.
- Copying a whole function to another project.
- Putting inputs in another order.

## Done when

- [ ] This document is agreed
- [x] The engine, module checks, web server and page have tests, including inputs, return, functions inside functions, two stacks at once, and going too deep
- [x] Breakpoints and steps work inside functions
- [x] The guides teach it by taking a project with copied blocks and turning them into a function
- [ ] It has been tried on a real Pi
