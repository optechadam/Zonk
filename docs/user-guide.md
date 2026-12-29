# Zonk user guide

> **Draft.** Zonk is still being built. This guide shows how it will work, and some of it may change.

With Zonk you build a program by snapping blocks together, and real things happen: lights turn on, buzzers play and sensors tell you what's going on around them.

Your blocks run on a small computer called a Raspberry Pi, or Pi for short. You build them on a web page that the Pi shows. Zonk starts by itself when the Pi turns on, so there's no program to open.

To open Zonk on the Pi itself, open its web browser and go to `http://localhost`. To open it from another computer, go to your Pi's name, such as `http://zonk-07.local`. That only works if your Pi has been set up to let other computers in.

Each lesson below builds on the one before it. The lessons open at the right of the blocks too, so you can read and build at the same time.

## Hello Zonk

The first program in any language says hello. Yours will too, and it needs no parts plugged in.

1. Press **Pick a project**, then **New project**, and give it a name, such as "Hello".
2. Open the **Events** drawer and drag **when started** into the empty space.
3. Open the **Variables** drawer. **print** is at the top. Drag it under **when started** until it snaps on.
4. Click the word `hello` in **print** and change it to `hello Zonk`.
5. Press **ZONK!**.

```zonk
when started
  print ["hello Zonk"]
```

Your words show in the **console**, the panel under your blocks. The console shows what your project prints while it runs. Its title opens and closes it, and you can drag its top edge to make it taller.

ZONK! stays pressed in, and says **Starting** beside it, until the Pi answers. Rev, the Zonk runner, stands to the right of ZONK! while a project is open. While your project runs, ZONK! turns into **Stop**, the tag beside it says **Running**, and Rev runs on the spot, swinging his arms. The tag says **Paused** when the debugger pauses your project, and **Still on** when its blocks are done but a light or a sound is still on. The line at the bottom of the page says the same in more words. If the page can't reach the Pi, it doesn't say anything is running, because it can't tell. The debugger says so too and turns its buttons off, the blocks lose their marks, and the sensor readings at the bottom go away. They all come back when the Pi answers again.

This project is done as soon as it has printed, so ZONK! comes back by itself. A project that keeps going, such as the doorbell you make later, runs until you press **Stop**.

**Try this:** add a second **print** under the first, with your own name in it. Each one prints a new line.

## Do things in order

Blocks under an event block run from the top down, one after another. Programmers call this a **sequence**. This one starts a race, with a second between each line. **wait** is in the **Control** drawer:

```zonk
when started
  print ["Ready"]
  wait [1] seconds
  print ["Steady"]
  wait [1] seconds
  print ["Go"]
```

Swap two of the print blocks and they print the other way round.

### Events start stacks

Every stack needs an event block on top. It tells Zonk when to run the blocks under it.

| Event block | When it runs |
|---|---|
| when started | When you press ZONK! |
| when I receive | When another stack broadcasts that message |
| when button pressed | Each time you press the button. See [Digital pins](#digital-pins) |
| when distance is less than | When something gets closer than the number you pick. See [Measure distance](#measure-distance) |

A stack with no event block on top doesn't run. That makes it a handy place to keep blocks you aren't using yet.

### Stacks run at the same time

You can have lots of stacks, and they all run at the same time. While they run, the blocks that are busy get a thick outline. When a block is done, its outline fades away over a second, so you can see the path your project took even when it runs fast.

These two stacks start together and take turns:

```zonk
when started
  print ["tick"]
  wait [1] seconds
  print ["tick"]
when started
  wait [0.5] seconds
  print ["tock"]
  wait [1] seconds
  print ["tock"]
```

The console shows tick, tock, tick, tock.

### Send a message

A stack can start other stacks with a message. **broadcast** starts every **when I receive** stack with that message, and goes straight on. **broadcast and wait** waits until those stacks are done before it goes on. All three are in the **Events** drawer.

```zonk
when started
  print ["Knock knock"]
  broadcast [who] and wait
  print ["Zonk"]
when I receive [who]
  wait [1] seconds
  print ["Who's there?"]
```

The console shows "Knock knock", then "Who's there?", then "Zonk". Change **broadcast and wait** to **broadcast**, and "Zonk" comes before "Who's there?", because the first stack doesn't wait any more.

**Try this:** make a countdown that prints 3, 2 and 1, a second apart, and then ZONK!.

## Loops and choices

Loops let your project do things again and again, and choices let it decide what to do. Nothing needs plugging in for this lesson: everything shows in the console.

### Loops

A loop runs the blocks inside it again and again. Zonk has three, in the **Control** drawer:

| Loop | Runs the blocks inside |
|---|---|
| repeat [10] | That many times |
| repeat [while] < > | Again and again, as long as the space is true. Pick **until** to go on until it's true instead |
| forever | Again and again, until the project stops |

```zonk
when started
  repeat [3]
    print ["Hip hip hooray"]
```

### Count with a variable

A **variable** is a name for something you want Zonk to remember, such as a count or a score. Press **New variable** in the **Variables** drawer, pick **number**, and call it `count`. Then **set** gives it a value, and **change by** adds to it:

```zonk
when started
  set [count] to [1]
  repeat [while] count < [6]
    print [count]
    change [count] by [1]
```

This prints 1, 2, 3, 4 and 5. "repeat while" is a **while loop**, the same as `while` in Python and JavaScript. It checks before each time round, so if the space is already false, the blocks inside don't run at all. "repeat until" is the same loop turned around: "until it's true" means "while it isn't".

A number variable starts at 0 each time you press ZONK!. Every variable holds one type of thing: a number, a string of letters, or true or false. [Types](#types) tells you more.

### Leave a loop early

To leave a loop in the middle, use **stop [this loop]**. Programmers call this **break**. It leaves the closest loop around it, and the project goes on with the blocks under that loop. Inside a loop that is inside another loop, it leaves only the inner one. So a forever can end too:

```zonk
when started
  forever
    change [count] by [1]
    if count > [3] then
      stop [this loop]
    print [count]
  print ["Done"]
```

This prints 1, 2 and 3, then "Done". "Stop this loop" only works inside a loop. Anywhere else, Zonk won't run the project and marks the block. Inside a function, it only leaves loops in that function.

### Make choices

**if** runs the blocks inside it only when its space is true. It's in the **Control** drawer. Press **+ else** on it to add an **else**, with a second set of blocks for when it's false. The **−** beside the word else takes it off again. The compare block, in the **Logic** drawer, gives true or false. It can check `=`, `≠`, `<`, `≤`, `>` or `≥`.

```zonk
when started
  repeat [5]
    change [count] by [1]
    if count = [3] then
      print ["three"]
    else
      print [count]
```

This prints 1, 2, "three", 4 and 5.

Press **+** to add an **else if**. It checks something else when everything above it was false, and it always goes above the else. Add as many as you need, with or without an else, and **−** takes the last one off.

```zonk
when started
  repeat [5]
    change [count] by [1]
    if count < [2] then
      print ["small"]
    else if count < [4] then
      print ["medium"]
    else
      print ["big"]
```

This prints "small", "medium", "medium", "big" and "big". Zonk checks each part in order and runs only the first one that is true, so 1 is "small" even though 1 is less than 4 too. Python writes **else if** as `elif`.

To check more than one thing at once, put them together with the other blocks in the **Logic** drawer:

| Block | Gives true when |
|---|---|
| < > and < > | Both are true |
| < > or < > | At least one is true |
| not < > | It's false |

```zonk
when started
  repeat [6]
    change [count] by [1]
    if (count > [2]) and (count < [5]) then
      print [count]
```

This prints only 3 and 4.

### Choose with a switch

When one value picks between many choices, a **switch** is easier to read than a row of **if** blocks. It's in the **Control** drawer. It checks its value once, then runs the blocks of the **case** that matches it. Each case has a number or a string typed in, the same type as the value. Put a string, or a string variable, in the switch and its cases turn into strings. Number cases have round ends and string cases square ones, like the blocks of each type. A number case can have decimals, such as 2.5.

Press **+** to add more cases, and **−** to take the last one off. Press **+ default** to add a **default**, which runs when no case matches, and the **−** beside the word default takes it off again. A switch doesn't need a default. If you take off a case or the default with blocks in it, the blocks stay on your building space.

```zonk
when started
  repeat [4]
    change [count] by [1]
    switch count
    case [1]
      print ["one"]
    case [2]
      print ["two"]
    default
      print ["lots"]
```

This prints "one", "two", "lots" and "lots". Only one case runs each time. If no case matches and there's no default, nothing in the switch runs. Strings match only if they are exactly the same, capital letters and spaces too.

Two cases can't check the same value, and a switch can't check a boolean, because an **if** does that. Zonk tells you before anything runs. Many languages have a switch: JavaScript, Java and C call it `switch`, and Python calls it `match`.

### Ask a question

Two blocks in the Variables drawer let someone type into your project while it runs. **ask [ ]** prints a question in the console and waits for an answer, typed in the line under it. Press **Enter** or **Answer** to send it. **ask** gives the answer as a string, and **ask for a number [ ]** gives a number. If the answer isn't a number, it says so and asks again.

```zonk
when started
  set [name] to [ask ["What's your name?"]]
  print ["Hi " + name]
  print [(ask for a number ["How old are you?"]) + 1]
```

The console opens by itself when a question is asked, and the line to type in flashes so you see it's waiting for you. Only the stack that asked waits: the others keep going. If two stacks ask at once, the first question is answered first. Stop ends the wait. A project that runs when the Pi turns on waits until someone opens it in Zonk and answers. Python's `input()` works the same way.

### Project: a guessing game

Now put it all together. Zonk picks a secret number from 1 to 100, and you guess until you get it. After each guess it tells you to go higher or lower. Make two number variables first, `secret` and `guess`. **random number from** is in the **Operators** drawer.

```zonk
when started
  set [secret] to [random number from [1] to [100]]
  repeat [until] guess = secret
    set [guess] to [ask for a number ["Guess my number"]]
    if guess < secret then
      print ["Higher"]
    if guess > secret then
      print ["Lower"]
  print ["You got it"]
```

`guess` starts at 0, and the secret is never 0, so the loop always runs at least once. Here's a trick: guess 50 first, then halfway between the numbers that are still possible each time. That way you never need more than 7 guesses. Programmers call it a **binary search**.

**Try this:** count your guesses with a third variable, and print how many it took at the end.

## Find bugs with the debugger

Every programmer writes **bugs**: blocks that don't do what they meant. Finding and fixing them is called **debugging**, and the **debugger** helps by letting you watch your project one block at a time.

Here is a project with a bug hidden in it. It's meant to add up the numbers from 1 to 10, which makes 55. Make two number variables, `count` and `total`, and build it:

```zonk
when started
  set [count] to [0]
  repeat [10]
    change [total] by [count]
    change [count] by [1]
  print [total]
```

### Guess, then run

Before you press ZONK!, guess what it prints. Then press it. The console says 45, not 55. The blocks look right, so where did 10 go? Time to debug.

### Watch it in slow motion

Press **Debugger** at the right edge of the page to open it beside your blocks. Turn on **Slow motion** and press ZONK! again. Every block turns gray except the one running now, so you can follow the path round the loop. Watch the **Variables** list in the debugger: `count` and `total` change as each block runs.

### Pause at a breakpoint and step

Turn slow motion off. Right-click **change total by count**, or hold your finger on it, and pick **Add breakpoint**. A stop sign shows on the block. Press ZONK!, and your project pauses just before that block, the first time round the loop.

Look at `count` in Variables. It's 0, so the first number added to `total` is 0. Press **Step** to do one block, and guess what will change before each press. Press **Continue** to run on to the breakpoint again, the next time round. The loop adds 0, 1, 2 and so on up to 9. It never adds 10.

### Fix it

The bug is in **set count to 0**: the counter starts in the wrong place. Change the 0 to 1. Changing the blocks stops the paused run. Click the stop sign to take the breakpoint off, and press ZONK!. Now it prints 55.

**Try this:** add up the numbers from 1 to 100 instead. Guess first: it's more than you might think.

### What the debugger can do

- **Breakpoint:** right-click a block, or hold your finger on it, and pick **Add breakpoint**. A stop sign shows on the block. When your project gets there, it pauses before that block. Click the sign, or pick **Remove breakpoint**, to take it off. Any block can have one. On an event block such as **when started**, the stack pauses each time it starts, before the first block under it. On a block that fits into a space, such as **+**, your project pauses before it works out the answer. In **wait until**, it pauses the first time it checks.
- **Step:** does one block, then pauses again. If your project isn't running, Step starts it paused before its first block. When several stacks are running, they take turns.
- **Pause:** pauses a running project. A stack that is waiting or playing a note finishes that block first.
- **Continue:** runs on until the next breakpoint.
- **Slow motion:** turn it on, then press ZONK!. Your project waits a moment before each block, so you can follow it. The slider sets how long, from 0.1 to 2 seconds, and you can move it while your project runs. Every block turns gray except the one each stack is doing now, which keeps its color and its outline. As a stack moves on, the blocks it just did fade back to gray, so you can see the path it took. The slower your project goes, the slower they fade, and the slower Rev runs: one stride for each block. Waits and notes keep their own length, and breakpoints still pause. Slow motion is on only while the debugger is open: close it and your project goes back to full speed.

The block that runs next has a dashed outline. While your project is paused, time stands still for it: waits and the timer don't move on.

The debugger also shows:

| Part | What it shows |
|---|---|
| Variables | The value of each variable right now, and its type. When a value changes, its row flashes the color of the variable blocks and the value pops. A list shows each item beside its position, with the item a block just read or changed marked "last used". A long list shows its first 20 items, and the line under them, such as "and 5 more", opens the rest |
| Blocks | The block each stack is doing: running, paused, waiting and for how long, or playing a note. **Show** finds the block |
| Timer | The project's timer, in seconds |
| Breakpoints | Every breakpoint in this project. **Show** finds the block and **Remove** takes it off |

Drag the debugger's title left or right to make it wider or narrower, or move to it with Tab and use the arrow keys. What doesn't fit scrolls under the title. When your project reaches a breakpoint, the debugger opens by itself, even if it was closed.

Zonk remembers your breakpoints, slow motion and the debugger's size in this web browser. They don't change your project, and a project that starts with the Pi never pauses at them or goes slowly.

Before you press Step, guess what will change. If a variable shows a value you didn't expect, the block just before it is a good place to look.

The debugger has two more buttons for functions, **Step over** and **Step out**. [Make your own blocks with functions](#make-your-own-blocks-with-functions) shows them.

## Count with for

"repeat" runs its blocks a number of times. Often you also want to know which time round it is: the first, the second, the third. The **for** loop does both. Nothing needs plugging in until the end of this lesson.

### Go through numbers

Make a number variable called `i`: press **New variable** in the **Variables** drawer and pick **number**. Then take **for** from the **Control** drawer. It has two empty spaces. Drag the `i` block from the **Variables** drawer into the first one, and **numbers from** from the **Lists** drawer into the second:

```zonk
when started
  for [i] in [numbers from [1] to [5]]
    print [i]
```

This prints 1, 2, 3, 4 and 5. Each time round, "for" puts the next number in `i`, then runs the blocks inside. Python has the same loop, and writes it `for i in`. Programmers often call a counting variable `i`.

In [Loops and choices](#loops-and-choices), counting took a "set", a "repeat while" and a "change by". "for" does all three, so there's no count to forget to change.

**numbers from** counts from the first number to the last, and the last number is included.

The first space takes only a variable's block, because "for" puts each item in it. Once a list is in the second space, the variable has to be the same type as the list's items: a number variable for a list of numbers, a string variable for a list of strings. A variable of another type won't go in, and Zonk says why.

### Numbers from is a list

Print the block by itself to see what "for" is going through:

```zonk
when started
  print [numbers from [0] to [5]]
```

This prints `[0, 1, 2, 3, 4, 5]`. That is a **list**: several values in a row, in order. "for" takes them one at a time. [Keep a list](#keep-a-list) shows how to make lists of your own.

### Count down, and count in steps

When the first number is the bigger one, "numbers from" counts down:

```zonk
when started
  for [i] in [numbers from [10] to [1]]
    print [i]
    wait [1] seconds
  print ["Lift off"]
```

Press **+ by** on "numbers from" to count in steps. This prints 0, 5, 10, 15 and 20:

```zonk
when started
  for [i] in [numbers from [0] to [20] by [5]]
    print [i]
```

To count down in steps, use a number below 0, such as "numbers from 10 to 0 by -2". Counting by 0 never gets anywhere, so Zonk won't run it, and tells you to use a number that isn't 0.

### What the variable holds afterwards

`i` is an ordinary variable. When the loop ends, it still holds the last number:

```zonk
when started
  for [i] in [numbers from [1] to [3]]
    print [i]
  print [i]
```

This prints 1, 2, 3 and then 3 again. Open the debugger and press **Step** to watch `i` change each time round.

Two stacks that run at the same time shouldn't share a counting variable, because each would change the other's count. Give each loop its own, such as `i` and `j`.

### Chase around an LED ring

If you have an LED ring, plug it into the `PWM` socket. [More parts](#more-parts) tells you more about it. Its 20 LEDs are numbered 0 to 19, so the count goes from 0 to 19:

```zonk
when started
  for [i] in [numbers from [0] to [19]]
    set LED strip [PWM] LED [i] to red [0] green [128] blue [255]
    wait [0.1] seconds
```

Most code counts from 0, and a loop is where you notice it: 20 LEDs, counted from 0, end at 19.

Count by 2 to light every second LED:

```zonk
when started
  for [i] in [numbers from [0] to [19] by [2]]
    set LED strip [PWM] LED [i] to red [255] green [0] blue [0]
```

**Try this:** make the chase run backwards, from LED 19 to LED 0. Then light the LEDs you skipped in another color.

## Keep a list

A variable remembers one thing. A **list** remembers many, in order: the scores of a game, the last ten readings of a sensor, the names of your team. Nothing needs plugging in until the project at the end.

### Make a list

Press **New variable** and pick **list**. A second row opens that asks what the list holds: keep **numbers**. Call it `scores`. A list holds one type, so there are lists of numbers, lists of strings and lists of booleans. List blocks are in the **Lists** drawer, and a block that gives a list has its own shape, with cut corners.

```zonk
when started
  set [scores] to [list of numbers [7] [3] [9]]
  print [scores]
  print [length of [scores]]
```

This prints `[7, 3, 9]`, and then 3, because the list has three items. The **list of** block comes out of the drawer with one space. Press **+** on it for one more space, and **−** to take the last one off. Its menu says what it holds: pick **numbers**, **strings** or **booleans**. If you change it, blocks of the old type are moved out, and what you typed comes back if you change it back.

### Add to it and read from it

A list variable starts empty each time you press ZONK!. "add" puts a value at the end, and "item of" reads one:

```zonk
when started
  add [7] to [scores]
  add [3] to [scores]
  add [9] to [scores]
  print [item [0] of [scores]]
  print [item [2] of [scores]]
```

This prints 7 and 9. Each item has a **position**, and positions count from 0, the same as the LEDs on the ring. The first item is item 0, and the last item of a list of three is item 2.

"replace item" puts a new value in place of an item, and "delete item" takes one out. The items after it move up one:

```zonk
when started
  set [scores] to [list of numbers [7] [3] [9]]
  replace item [1] of [scores] with [5]
  delete item [0] of [scores]
  print [scores]
```

This prints `[5, 9]`.

### Go through it with for

"for" goes through any list, not only "numbers from". Make two number variables, `score` and `total`:

```zonk
when started
  set [scores] to [list of numbers [7] [3] [9]]
  for [score] in [scores]
    change [total] by [score]
  print [total]
```

This prints 19. Each time round, `score` holds the next item. The variable has the type of the list's items, so a list of strings needs a string variable.

### An item that isn't there

This list has items 0, 1 and 2. Ask for item 3:

```zonk
when started
  set [scores] to [list of numbers [7] [3] [9]]
  print [item [3] of [scores]]
```

Zonk stops that stack and tells you why: "scores has 3 items (0–2), so there's no item 3." It never makes up a value. When you aren't sure how long a list is, check with "length of" first:

```zonk
when started
  set [scores] to [list of numbers [7] [3] [9]]
  if [length of [scores]] > [3] then
    print [item [3] of [scores]]
  else
    print ["There is no item 3"]
```

### A copy is a copy

Make a second list of numbers, `backup`. Setting one list to another makes a copy:

```zonk
when started
  set [scores] to [list of numbers [7] [3] [9]]
  set [backup] to [scores]
  add [100] to [backup]
  print [scores]
  print [backup]
```

This prints `[7, 3, 9]` and then `[7, 3, 9, 100]`. Changing `backup` leaves `scores` alone. The debugger shows both lists with each item's position, and marks the item a block just read or changed.

### Project: a steady distance

A distance sensor's readings jump about a little. Programmers smooth them by keeping the last few and taking their average. Plug a distance sensor into `D22`. Make a list of numbers, `readings`, and two number variables, `reading` and `total`:

```zonk
when started
  forever
    add [distance [D22] in [cm]] to [readings]
    if [length of [readings]] > [10] then
      delete item [0] of [readings]
    set [total] to [0]
    for [reading] in [readings]
      change [total] by [reading]
    print [total ÷ [length of [readings]]]
    wait [0.5] seconds
```

Each time round, the newest reading goes on the end. Once there are more than 10, the oldest one, item 0, comes off. So the list always holds the last 10 readings, and the loop adds them up.

Without the "if", the list would grow for ever. A list holds 1,000 items at most, and Zonk stops the stack if a loop keeps adding past that.

The **Lists** drawer has more blocks under its headings. "average of" does the adding up and dividing in one block, "sort" puts a list in order, and "split" cuts a string into a list.

**Try this:** print "Close" when the average is under 20, so one odd reading doesn't set it off. Then swap the loop and the division for "average of".

## Digital pins

Now let's make something happen in the real world. Your parts plug into the sockets on your Pi. Each socket has a name printed next to it, such as `D5`. The sockets whose names start with **D** are **digital**: each pin in them is either on or off, like a light switch, with nothing in between.

Plug in these four parts:

| Part | Socket |
|---|---|
| Touch sensor | `D24` |
| LED | `D18` |
| Button with a light | `D16` |
| Buzzer | `D5` |

You can use other sockets too. Every block for a part has a list where you pick the socket it's plugged into. A new block starts on `D5` for a digital part, `A0` for an analog part and `I2C` for a screen, so change it if your part is somewhere else. Two parts can't share a socket.

Every block for a part starts with a small picture of that part, so you can match the block to the part in your hand. The button's blocks start with a button and the buzzer's with a buzzer, even when they sit beside other blocks of the same color.

### Read a pin

Reading a digital pin gives a boolean: true when it's on, false when it's off. **read digital** is in the **Sensors** drawer, and it reads any digital socket, whatever is plugged in:

```zonk
when started
  forever
    print [read digital [D24]]
    wait [0.5] seconds
```

Press ZONK!, then touch the touch sensor's pad and watch false turn to true. Let go and it's false again.

Now take the **read digital** block out, and put **touch sensor [D24] touched?** in its place. It reads the same pin, and its name says what the pin means. A socket holds one part, so the two can't be in your project at once.

```zonk
when started
  forever
    print [touch sensor [D24] touched?]
    wait [0.5] seconds
```

### Turn a pin on and off

A part can turn a pin on and off too. **turn LED** is in the **Lights** drawer:

```zonk
when started
  turn LED [D18] [on]
  wait [1] seconds
  turn LED [D18] [off]
```

Put it in a loop with a wait after each turn, and it blinks:

```zonk
when started
  forever
    turn LED [D18] [on]
    wait [0.5] seconds
    turn LED [D18] [off]
    wait [0.5] seconds
```

Without the waits, it would blink so fast that it looks on all the time.

### Make a doorbell

A forever loop can check a pin again and again, but an event block is easier: **when button [D16] pressed** starts its stack each time the button's pin turns on. Make a new project and snap these blocks together:

```zonk
when button [D16] pressed
  play note [E5] for [0.3] seconds on [D5]
  play note [C5] for [0.5] seconds on [D5]
```

Press **ZONK!**, then press the button on `D16`. You should hear two notes. Pressing the button again while the notes are still playing does nothing, so the tune never gets mixed up.

This project keeps going, waiting for the next press, until you press **Stop**. Stop turns off your lights and sounds too, and the button says ZONK! again, ready for the next run.

**Try this:** make the LED stay on while you hold the button down, and go off when you let go. You need **forever**, **if** with **else**, and **button [D16] pressed?**.

### Digital parts

These parts plug into a digital socket. Pick the socket on the block.

| Part | Blocks | What it does |
|---|---|---|
| Button with a light | when button pressed, button pressed?, turn button light on or off, button light on? | A button to press, with a light inside it |
| Touch sensor | when touch sensor touched, touch sensor touched? | Notices a finger on its pad. Nothing needs to move |
| Motion sensor | when motion sensor sees movement, motion sensor sees movement? | Notices a person or animal moving in front of it, up to a few meters away |
| LED | turn LED on or off, LED on?, flash Morse on LED | A light on its own |
| Relay | turn relay on or off, relay on?, in the Motion drawer | A switch that Zonk flips, for a fan, a pump or a lamp with its own battery |
| Buzzer | play note, start tone, stop buzzer, play tune, play Morse | Plays notes and tunes. [Make music](#make-music) shows how |

"read digital [D5]" is false when nothing is plugged in.

"LED on?" and "relay on?" tell you whether Zonk has turned that pin on, so your blocks can check before they switch it. They can't tell whether the relay really clicked, or whether anything is plugged in.

The motion sensor needs about a minute to settle after the Pi turns on, and it stays on for a few seconds after the movement stops.

Never connect the relay to a wall socket. Mains power can kill. Ask your teacher before you wire anything to it.

## Analog pins

A digital pin is on or off. An **analog** pin gives a number, so it can tell you how much: how bright, how wet, how loud, or how far a knob is turned. The sockets whose names start with **A** are analog: `A0`, `A2`, `A4` and `A6`. Zonk gives each reading as a number from 0 to 100.

Plug a light sensor into `A0`, and keep the LED on `D18`.

### Read a level

**read analog** is in the **Sensors** drawer. It reads any analog socket, whatever is plugged in:

```zonk
when started
  forever
    print [read analog [A0]]
    wait [0.5] seconds
```

Press ZONK!, then cover the sensor with your hand. Watch the number go down. Shine a light on it and watch it go up. Write down the number you see in the dark, and the one you see in the light.

Now put **light level [A0]** in place of **read analog**. It's the same number from the same pin, with a name that says what it means:

```zonk
when started
  forever
    print [light level [A0]]
    wait [0.5] seconds
```

### Project: a night light

Pick a number between your dark one and your light one. Here it's 30. **when light level** starts its stack when the level goes past your number: pick `<` for below it, and `>` for above it. Two stacks make a night light:

```zonk
when light level [A0] [<] [30]
  turn LED [D18] [on]
when light level [A0] [>] [30]
  turn LED [D18] [off]
```

Press ZONK!, then cover the sensor. The LED turns on, and when you take your hand away it turns off. A level has to move a little way back past your number before its stack can start again, so a flicker around 30 doesn't switch it on and off.

If it's already dark when you press ZONK!, the `<` stack starts straight away, so the LED comes on. After that, each stack starts once each time the level goes past 30, not again and again while it stays there. Another way to write it checks the level again and again in a forever loop:

```zonk
when started
  forever
    if light level [A0] < [30] then
      turn LED [D18] [on]
    else
      turn LED [D18] [off]
    wait [0.1] seconds
```

**Try this:** plug a knob into `A2`, and make it pick how fast the LED blinks. "wait" takes a number of seconds, so try "knob position" divided by 100.

### Analog parts

These plug into an analog socket. Each gives a number from 0 to 100.

| Part | Blocks | What the number means |
|---|---|---|
| Light sensor | light level, when light level > or < a number | 0 in the dark, higher in brighter light |
| Moisture sensor | moisture level, when moisture level > or < a number | 0 in dry air, higher in wetter soil |
| Sound sensor | sound level, when sound level > or < a number | 0 when it's quiet. A clap jumps up for a moment |
| Knob (rotary angle sensor) | knob position, when knob > or < a number | 0 turned all the way one way, 100 all the way the other |

For any of them, print the level in a forever loop first to see the numbers your sensor gives. Then pick the number for your "when" block.

"read analog [A0]" gives what the sensor really sends, and a part's own block puts words on it. A socket holds one part, so a reader can't share a socket with another block in your project.

Only the moisture sensor's prongs go in the soil. Keep its top part and the cable dry.

## PWM

A digital pin is on or off, so an LED on one is lit or dark. To make it half as bright, the Pi uses a trick: it switches the pin on and off very fast, and changes how much of the time it's on. This is **PWM**, short for pulse-width modulation. A **pulse** is one stretch of on, and its width is how long it lasts. Dimmers, fans and robot arms all work this way.

Only the socket named `PWM` can do it. Take the LED out of `D18` and plug it into `PWM`.

### Dim a light

**turn [PWM] on [50] percent of the time** is in the **Lights** drawer. The number says how much of the time the pin is on:

```zonk
when started
  turn [PWM] on [10] percent of the time
  wait [2] seconds
  turn [PWM] on [50] percent of the time
  wait [2] seconds
  turn [PWM] on [100] percent of the time
  wait [2] seconds
  turn [PWM] on [0] percent of the time
```

The LED is dim, then brighter, then as bright as it gets, then off. At 10 it's on for a tenth of the time and off for the rest. The Pi switches it a thousand times a second, far too fast to see, so your eye sees a steady, dimmer light. In [Digital pins](#digital-pins), a blink with no waits looked on all the time. This is the same thing, done on purpose.

0 is off and 100 is on all the time. A number past either end goes to that end, and the console tells you: "A socket can be on from 0 to 100 percent of the time, so it went to 100 instead of 150."

### Fade up and down

The "for" loop from [Count with for](#count-with-for) can go through the percentages. Make a number variable `i`:

```zonk
when started
  forever
    for [i] in [numbers from [0] to [100] by [5]]
      turn [PWM] on [i] percent of the time
      wait [0.05] seconds
    for [i] in [numbers from [100] to [0] by [-5]]
      turn [PWM] on [i] percent of the time
      wait [0.05] seconds
```

The LED fades up for a second, then down for a second, again and again. Change the waits to make it breathe slower or faster.

### Turn a servo

A **servo** is a small motor that turns its arm to an angle and holds it there. It uses PWM another way: 50 times a second it gets a pulse, and it reads the width of that pulse as an angle. A short pulse means one end, and a long pulse the other. Zonk works out the pulse, and you give the angle.

A socket holds one part, so take the LED out of `PWM`, plug the servo in, and make a new project. **turn servo** is in the **Motion** drawer:

```zonk
when started
  turn servo [PWM] to [0] degrees
  wait [1] seconds
  turn servo [PWM] to [90] degrees
  wait [1] seconds
  turn servo [PWM] to [180] degrees
```

0 is one end, 180 is the other, and 90 is the middle. The number says where the arm points, not how far it turns, so "turn servo to 90 degrees" twice leaves it at 90. A number past either end turns it all the way to that end, and the console tells you, such as "The servo turns from 0 to 180 degrees, so it went to 180 instead of 270." The arm takes a moment to get there, so put a short wait after each turn. When your project stops, the servo lets go, and you can turn the arm by hand.

### Sweep the arm

"servo [PWM] angle" gives the angle your project last told the servo. Add 10 to it each time round a loop, and the arm sweeps from one end to the other:

```zonk
when started
  turn servo [PWM] to [0] degrees
  wait [0.5] seconds
  repeat [18]
    turn servo [PWM] to [servo [PWM] angle + [10]] degrees
    wait [0.1] seconds
```

A servo can't tell Zonk where its arm really is, so "servo angle" is where the arm was sent: it may still be on its way, or something may be in the way. Ask for it before your project has turned the servo, and Zonk stops that stack and says to turn it first.

**Try this:** plug the knob from [Analog pins](#analog-pins) into `A2`, and make it set the LED's brightness. "knob position" goes from 0 to 100, the same as the percentage. Then swap the LED for the servo and make the knob set its angle: the angle goes up to 180, so times the knob's number by 1.8.

## More parts

The temperature and humidity sensor plugs into a digital socket too, but it sends numbers, not just on or off. "temperature in °C or °F" tells you how warm the air is, and "humidity" how much water is in it, from 0 to 100 percent.

A servo and a dimmed LED plug into the `PWM` socket, and only that one. [PWM](#pwm) shows both.

An LED ring, stick or strip plugs into the `PWM` socket too, and the same LED strip blocks work for all of them. Each LED can be any color you mix from red, green and blue, each from 0 to 255. The ring has 20 LEDs, numbered 0 to 19, not 1 to 20: most code counts from 0, so the first LED is LED 0 and the last is LED 19. "set LED strip LED" sets one and leaves the others as they are, so you can light them one at a time:

```zonk
when started
  set [n] to [0]
  repeat [20]
    set LED strip [PWM] LED [n] to red [0] green [128] blue [255]
    change [n] by [1]
    wait [0.1] seconds
```

"set all of LED strip" sets every LED at once, and "turn LED strip off" turns them all off. An LED number past the end of your strip, such as LED 20 on the ring, lights nothing, because there's no LED there. When your project stops, the strip goes dark.

A screen plugs into an `I2C` socket. Any of the three works. It shows two lines of 16 letters.

| Screen | Blocks |
|---|---|
| 16 x 2 LCD, white on blue | show on screen, clear screen |
| LCD RGB Backlight | show on color screen, clear color screen, set color screen light |

"show" puts text on line 1 or line 2, in place of what was there. Any type fits, so you can show a number straight from a sensor:

```zonk
when started
  forever
    show [distance [D22] in [cm]] on screen [I2C] line [1]
    wait [0.2] seconds
```

The color screen mixes its light from red, green and blue, each from 0 to 255. Red 255, green 0, blue 0 is red. All three at 255 is white. Try others and see what you get.

What you show stays on the screen while your project runs. Stop clears it. If the screen's cable comes out, push it back in: your text and color come back by themselves within about a second.

The temperature and humidity sensor measures once every two seconds, so give it a moment to catch up. Breathe on it and watch the humidity go up. To switch on a fan when it gets warm, use `forever` and `if`:

```zonk
when started
  forever
    if temperature [D5] in [°C] > [25] then
      turn relay [D26] [on]
    else
      turn relay [D26] [off]
```

The relay is only for things with their own battery. Never connect it to a wall socket.

## Measure distance

The distance sensor sends out a sound too high for you to hear, then listens for the echo. You can measure in **cm** or **inches**. Pick one on the block.

This alarm beeps when something gets close:

```zonk
when started
  forever
    if distance [D22] in [cm] < [20] then
      play note [A5] for [0.1] seconds on [D5]
    wait [0.1] seconds
```

It can measure up to 350 cm, which is about 138 inches. If nothing is in the way, it says 350 cm.

To wait until something comes close, use a while loop. This beeps once when something comes closer than 20 cm:

```zonk
when started
  repeat [while] distance [D22] in [cm] > [20]
    wait [0.1] seconds
  play note [A5] for [0.5] seconds on [D5]
```

Or leave a forever loop when it happens, with **stop [this loop]**:

```zonk
when started
  forever
    if distance [D22] in [cm] < [20] then
      stop [this loop]
    wait [0.1] seconds
  play note [A5] for [0.5] seconds on [D5]
```

## Make music

There are two ways to play music.

**Play note** plays one note for as many seconds as you say. Use it for beeps, doorbells and sound effects.

**Play tune** plays a whole piece of music that you draw on a grid. Higher squares are higher notes, and longer bars are longer notes. To start one, open the list on the "play tune" block and pick **New tune**. Tap a square to add a note, and drag it sideways to make it longer. Tap a note to remove it. **Play** lets you hear it on your buzzer.

Give each tune a name, then put them in order to build a song:

```zonk
when started
  set tempo to [120] beats per minute
  play tune [intro] on [D5]
  repeat [2]
    play tune [verse] on [D5]
    play tune [chorus] on [D5]
```

**Tempo** is how fast the beat goes. A bigger number is faster. It changes your tunes, but not "play note", because that block uses seconds.

A buzzer plays one sound at a time. If two blocks use the same buzzer, the newest sound wins.

## Send Morse code

Morse code spells words with short dots and long dashes. You work out the code, and Zonk gets the timing right.

| Type | To make |
|---|---|
| `.` | A dot |
| `-` | A dash |
| space | The next letter |
| `/` | The next word |

```zonk
when button [D16] pressed
  flash Morse [... --- ...] on [D16]
```

The block shows what your code spells. This one says SOS. Tap the code to get buttons for dots, dashes and spaces.

## Types

You've already met three kinds of value without their names. "read analog" in [Analog pins](#analog-pins) gives a **number**. "read digital" in [Digital pins](#digital-pins) gives true or false. And `"hello Zonk"` in [Hello Zonk](#hello-zonk) is text. The kind of value is called its **type**. Real programming languages have types too, with the same names.

### Shapes and types

Look at the ends of a block that gives a value. Its shape tells you its type, and it only fits a space with the same shape.

| Shape | Type | What it holds | Examples |
|---|---|---|---|
| Round ends | **number** | Any number, whole or with decimals | `7`, `-2.5`, read analog, distance, timer |
| Square ends | **string** | Text: letters, digits, spaces and symbols in a row | `"hello Zonk"`, `"D5"`, `"42"` |
| Pointed ends | **boolean** | `true` or `false` | read digital, button pressed?, distance < 20 |
| Cut corners | **list** | Several values of one type, in order | `[7, 3, 9]`, numbers from, split |

### Make a variable

A **variable** is a name for something you want Zonk to remember, such as a score. You met a number variable in [Loops and choices](#loops-and-choices). Press **New variable** in the Variables drawer. Pick its type, then keep the name Zonk suggests, such as `num`, `str` or `bool`, or type your own. If you pick **list**, also pick what it holds: numbers, strings or booleans. A variable keeps its type for good. If you need another type, make another variable.

Each time your project starts, number variables go back to 0, strings go back to empty, and booleans go back to false. If you want to start from something else, use a "set" block under "when started".

Only number variables have a "change by" block. For the others, use "set".

A variable can also hold a list of numbers, a list of strings or a list of booleans. It starts empty. [Keep a list](#keep-a-list) shows how to use one.

### Turn one type into another

Some languages change a value's type by themselves, and each guesses differently: `"3" + 4` gives `"34"` in one and 7 in another. Zonk never guesses. A space that needs a number takes only a number, and if you drop a block there that doesn't fit, Zonk tells you why, such as "That space needs a number, and this block gives a string." When you want another type, you use a block for it, so you can see it happen.

| Block | Gives | Example |
|---|---|---|
| [number] as a string | string | `3 as a string` gives `"3"` |
| format [number] with [2] decimal places | string | `format 2.675 with 2 decimal places` gives `"2.68"` |
| [string] as a number | number | `"42" as a number` gives 42 |
| is [string] a number? | boolean | `is "4x" a number?` gives false |
| [boolean] as a string | string | `true as a string` gives `"true"` |

`+` with two strings joins them. So to print a reading with words in front, turn the number into a string first. With the light sensor still on `A0`:

```zonk
when started
  forever
    print ["Light is " + (light level [A0] as a string)]
    wait [1] seconds
```

A distance has decimals. "format" rounds it as it turns it into a string, so `format 12.3456 with 2 decimal places` gives `"12.35"`.

`×` with a string and a number repeats it: `"ha" × 3` gives `"hahaha"`. Those blocks are in the Operators drawer, under **Strings**. "contains" and "is it a number?" give true or false, so they're in the Logic drawer.

You may see numbers like `0.30000000000000004` when you write `0.1 + 0.2` as a string. That's real: computers store most decimals as a number very close to them. Use "format" to round it.

### Compare strings

The Logic drawer has one compare block. Pick its sign from the dropdown: < (less than), ≤ (at most), = (equal), ≠ (not equal), ≥ (at least) or > (more than). The true block works the same way: its dropdown turns it into false. Most programming languages write ≤, ≠ and ≥ as `<=`, `!=` and `>=`.

The sum block in the Operators drawer works the same way. It starts as +, and its dropdown turns it into − (minus), × (times) or ÷ (divide). Most programming languages write × and ÷ as `*` and `/`.

÷ gives decimals: 7 ÷ 2 is 3.5. To share things out whole, use the two blocks under it. **whole part of** 7 ÷ 2 gives 3, how many whole times 2 fits in 7, and **remainder of** 7 ÷ 2 gives the 1 left over. Python writes them as `7 // 2` and `7 % 2`. The whole part rounds down, so the whole part of −7 ÷ 2 is −4, and the remainder is 1.

Strings are compared exactly, so `"Yes" = "yes"` is false. To ignore capitals, use "in lowercase" first: `(answer in lowercase) = "yes"`.

### Print and log

Two blocks at the top of the Variables drawer show what your project is doing. Both take any type.

| Block | Where it goes | Kept? |
|---|---|---|
| **print [ ]** | The **console**, under your blocks | No. Each run starts with an empty console |
| **log [ ]** | The **log**, on the Pi, with the time | Yes, so you can look back later |

Print what someone using your project should see, such as a score. Log what you'd want to know later if something went wrong. Real programmers do the same: Python has `print` for one and `logging` for the other.

The console is a bar under your blocks. It opens the first time your project prints, and stays open while you work. Press its title, **Console**, to open or close it, and drag its top edge to make it bigger or smaller.

The **log** is your project's diary. Press **Log** at the top to see what your project did, even when you weren't watching. It shows when the project started and stopped, any problems, and what your log blocks wrote.

**Try this:** make the doorbell count. Make a number variable called `presses`, and print a string that says how many:

```zonk
when button [D16] pressed
  change [presses] by [1]
  print ["Pressed " + ((presses as a string) + " times")]
```

One + block joins two strings, so put one inside the other to join three.

## Make your own blocks with functions

When you build the same blocks in more than one place, make them a **function** once and use it wherever you need it. Programmers do this all the time.

### Blocks built twice

Here the button blinks the LED three times, and the touch sensor blinks it once. The blinking blocks are built twice:

```zonk
when button [D16] pressed
  repeat [3]
    turn LED [D18] [on]
    wait [0.2] seconds
    turn LED [D18] [off]
    wait [0.2] seconds
when touch sensor [D24] touched
  repeat [1]
    turn LED [D18] [on]
    wait [0.2] seconds
    turn LED [D18] [off]
    wait [0.2] seconds
```

To make both blink slower, you'd have to change four waits, and it's easy to miss one. A function puts the blinking in one place.

### Make a function

1. Open the **Functions** drawer and press **Make a function**.
2. Type a name, such as `blink`.
3. Add any **inputs** the function needs, such as a number called `times`. Each input has a name and a type. For a list, pick "list", then what the list holds. A function can have no inputs at all.
4. Pick what it **gives back**: nothing, a number, a string, a boolean or a list. Most functions give back nothing.
5. Press **Make it**. A **function blink** block appears, with a round **times** piece on it. Build the function's blocks under it.

Each input is drawn on the function block in the shape of its type: round for a number, square for a string and six-sided for a boolean. What a function gives back comes after **gives**, in the same way. The samples here write the function block as text, with each input and its type in brackets, such as `function blink (times: number)`.

The drawer now has a **call blink times** block. Using a function is called **calling** it. A function never runs by itself: something has to call it. Put the call block in any stack, fill in its input, and the stack runs `blink`'s blocks, then carries on below. The drawer also has a block for each input, such as **times**. Those only work inside the function's own blocks.

Move one copy of the blinking blocks under the function block, put **times** in the repeat, and call it from both stacks:

```zonk
function blink (times: number)
  repeat [times]
    turn LED [D18] [on]
    wait [0.2] seconds
    turn LED [D18] [off]
    wait [0.2] seconds
when button [D16] pressed
  call blink times [3]
when touch sensor [D24] touched
  call blink times [1]
```

Now change a wait in `blink`, and both stacks blink slower. If you change a function, every place that uses it changes too. To start a project with a function called `main`, put **call main** under **when started**.

### Inputs are copies

An input is a **copy** of what you put in. If you put a variable in it, the function gets the variable's value. The function can change its copy with **set times to** or **change times by**, and your variable stays the same. Programmers call this **passing by value**.

```zonk
function countdown (from: number)
  repeat [while] from > [0]
    print [from]
    change [from] by [-1]
when started
  set [start] to [3]
  call countdown from [start]
  print [start]
```

This prints 3, 2 and 1, then 3 again: `countdown` changed its copy, and `start` is still 3.

### Give back a value

A function can work something out and give back the answer. Pick a type under **gives back** when you make it. Inside it, **return** ends the function and gives back the answer:

```zonk
function average (a: number, b: number) gives number
  return [(a + b) ÷ [2]]
when started
  print [call average a [2] b [4]]
```

This prints 3. A function that gives something back has a call block with the shape of its type, so `call average a (2) b (4)` fits anywhere a number does. It also has a call block for a stack, which runs the function and ignores its answer. If your function can reach its end without a return, Zonk tells you when you press ZONK!. In a function that gives nothing back, **return** ends it early.

### Change or delete a function

Right-click the function block and pick **Change name or inputs** to rename it or change its inputs. Every block that uses it changes too. An input's type, and what the function gives back, can't change: remove the input and add a new one instead. A function that something still uses can't go in the trash. Pick **Delete function** to delete it together with the blocks that use it, and press Undo if you didn't mean to.

A function can use other functions, and even itself. If functions go more than 100 deep inside each other, Zonk stops that stack, because it probably never stops on its own.

### Debug a function

[The debugger](#find-bugs-with-the-debugger) works inside functions too. Add a breakpoint to **call countdown from**, and press ZONK!. When your project pauses there, press **Step**: it goes into `countdown` and pauses before its first block. Two more buttons help:

- **Step over:** like Step, but a function that the block uses runs all at once, and your project pauses after it.
- **Step out:** runs the rest of the function your project is paused in, and pauses after the block that used it. You can press it only inside a function.

While a stack is inside a function, the debugger's **Blocks** list also shows its **call stack**: the function it is in, the value of each input, and the block that used it. A function inside a function shows both, the innermost first.

Step into `countdown` and watch its call stack: `from` goes down with each round, while `start` in Variables stays at 3.

**Try this:** make a function called `is dark` that gives back a boolean: whether the light level is below 30. Then use it in the night light from [Analog pins](#analog-pins), in place of the compare block.

## Set up your building space

- **Keep the drawer open:** turn on **Keep open**, below the list of block drawers. The drawer then stays there while you build. Turn it off to get more room.
- **Move around your blocks:** turn the mouse wheel to go up and down, and hold Shift while you turn it to go left and right. You can also drag the empty space behind your blocks.
- **Read the lessons:** press **Lessons** at the right edge of the page. Each lesson is one part of this guide, and shows its blocks just as they look in your drawers. You can't drag them out, so build them yourself. A word with a dotted line under it is a part of Zonk: press it, and a ring goes around that part on the page. Steps with numbers have **Show me step by step**, which goes through them one at a time with **Back** and **Next** and rings the part each step needs. The lessons and the debugger share that space, so opening one closes the other. The button with an arrow coming out of a box opens the lessons in a tab of their own, which you can put beside your blocks.
- **Make blocks bigger or smaller:** press **+** or **−** at the bottom right, or hold Ctrl and turn the mouse wheel over your blocks. On a Mac, hold Cmd, or pinch on the trackpad. The blocks grow around the pointer, and the rest of the page stays the same size. Zonk remembers the size you pick.
- **See all your blocks:** press the button just above those two. Zonk makes the blocks as small as it takes to show every one, and puts them in the middle. A small project goes back to the size it started at.

## Your work is saved for you

Zonk saves while you work. It also keeps earlier copies, called checkpoints, and makes one each time you press ZONK!.

If you change your mind:

- **Undo**, the arrow that bends to the left at the top, takes back your last change. Press it again to go back further. **Redo**, the arrow that bends to the right, puts it back.
- **Checkpoints** take you back to an earlier copy of your project. Your newest blocks are kept too, so you can't lose them by looking back.

You can also save a checkpoint yourself and give it a name, such as "works great".

If the page can't reach the Pi, keep building. Your blocks are safe in your web browser, and Zonk sends them when the Pi is back.

If the Pi can't save your blocks, the top says "Not saved yet" and a message over your blocks says why and what to try, such as splitting a project that has grown too big. Your blocks stay safe in your web browser meanwhile. The message goes away once a save works.

If you close the page while your project is too big to save, those last changes can't be saved. Next time, the project opens as the Pi last saved it, and a message says your last changes weren't saved and why.

## Copy, rename and delete

- **Copy blocks:** click a block, then press Ctrl and C together. Everything below it comes too. Ctrl and V pastes it, even in another project. You can also right-click a block, or hold your finger on it, and pick **Duplicate**.
- **Delete blocks:** right-click a block, or hold your finger on it, and pick **Delete**. You can also click it and press Delete. The block goes, with any blocks in its spaces, and the blocks under it move up to close the gap. An event block such as **when started** takes its whole stack with it. The menu says how many blocks will go. You can also drag a block onto the trash can: everything below it goes too. Undo brings blocks back.
- **Your projects:** press the button with your project's name at the top. Press a project in the list and its buttons show under it: **Open**, **Rename**, **Duplicate**, **Save to a file** and **Delete**. Press it again to put them away. Pressing a project twice quickly opens it too.
- **Try something without losing what works:** choose a project in that list, press **Duplicate** and give the copy a name. The copy has the same blocks, variables, tunes and functions, and you can change it as much as you like: the first project stays as it is. The copy starts with no checkpoints and an empty log, and it doesn't run when the Pi turns on until you switch that on.
- **Keep a copy outside the Pi:** choose a project in that list and press **Save to a file**. The file has the project's name and its blocks as they were last saved.
- **Deleted the wrong one?** Look under **Deleted projects** in the same list to get it back. The Pi keeps the last 20.
- **Clear out deleted projects:** under **Deleted projects**, press **Delete for good** beside one, or **Empty deleted projects** for all of them. Zonk asks first, because this can't be undone: a project deleted for good is gone from the Pi.

## Keep it running

Your project runs on the Pi, not on the web page. If you close the page, your project keeps going. Open the page again to see it or stop it.

If you change what your blocks do while your project runs, it stops at once, and the line at the bottom of the page says **Stopped, because the blocks changed.** That way the Pi never runs blocks you can't see any more. Press ZONK! to run your new blocks. Moving a stack to another spot doesn't stop anything, because it still does the same.

To make a project start by itself, turn on **Run when the Pi turns on** at the bottom of the page. After that, you don't even need a computer.

- Press ZONK! at least once first. The Pi starts the version you last ran with ZONK!, so press it again after you change your blocks.
- If two projects need the same part, only the one higher in the start order gets it. Zonk warns you when you turn on the switch, and when you press ZONK! on a project that starts by itself.
- **Start order**, next to the switch, lists the projects that start by themselves, from the top down. Pick one and move it with the arrows, or drag it by its handle. With the keyboard, press Tab until its handle is picked, then press the up and down arrow keys as many times as you need. You can also take one off the list, or add another. It says which ones won't start, and why.
- **My projects** also shows which projects start by themselves.

Two projects can run at the same time if they use different parts. If they both need the same one, Zonk tells you which project has it.

## When something isn't right

Zonk marks the block that had the problem and tells you what happened. Press **Show the block** to find it. Your other stacks keep going.

| Zonk says | Try this |
|---|---|
| I can't hear the distance sensor on D22. Is it plugged in? | Push the cable in at both ends, and check the socket name on your block. Your stack starts again by itself when the sensor answers. |
| Motion alarm is using the distance sensor on D22. | Stop that project, or plug your sensor into another socket. |
| This project is open somewhere else. | Another page has it open. You can look at it, run it and make a checkpoint. To change its blocks, its name or **Run when the Pi turns on**, press **Take over**. |
| This Pi doesn't know some of these blocks. | The project was made on a Pi with other parts. Your blocks are kept. Ask your teacher about the missing part. |
| I can't divide by zero. | Look at the number after ÷. If it's a variable, it may still be 0. |
| This space needs a number, but that block gives a string. | Swap in a block of the right shape, or use a block that turns one type into another. |
| I can't turn "4x" into a number. | Check the string with "is it a number?" before you use "as a number". |
| <, ≤, ≥ and > only put numbers or strings in order. | Use = or ≠ to compare booleans. |
| score is a string, so it can't change by an amount. | Use a "set" block instead. |
| That string would be longer than 10,000 letters. | Make it shorter. Check the number after ×. |
| I moved some blocks that didn't fit where they were. | Zonk checks types now, and this project was made before that. Each moved block has a note beside its old place. Put a block of the right shape in each empty space, then press ZONK! again. |
| Add a "when started" block so I know where to begin. | Put an event block on top of your stack. |

If nothing happens at all:

1. Did you press **ZONK!**?
2. Does your stack have an event block on top?
3. Does the socket on your block match the socket your part is plugged into?
4. What does your project's **Log** say?

Finding out why something doesn't work is called debugging. Everyone who writes programs does it, every day. The [debugger](#find-bugs-with-the-debugger) helps you do it.

## Words to know

| Word | What it means |
|---|---|
| Block | One step in your program |
| Stack | Blocks snapped together, running from top to bottom |
| Event | Something that starts a stack, such as a button press |
| Loop | Blocks that run again and again |
| Sensor | A part that measures something, such as distance |
| Socket | Where you plug in a part |
| Variable | A name for something Zonk remembers |
| Breakpoint | A block where your project pauses so you can look inside |
| Debugger | The panel that shows what your project is doing, one block at a time |
| Type | The kind of value: number, string, boolean, or a list of one of them |
| Number | A value you can do math with, such as 7 or 2.5 |
| String | Text: letters, digits, spaces and symbols in a row |
| Boolean | A value that is either true or false |
| Broadcast | A message from one stack to the others |
| Function | Blocks with a name, which you can use like one block |
| Call | Using a function: its blocks run, then the stack carries on |
| Input | A value a function gets each time it's used |
| Return | Ends a function and gives back its answer |
| Else if | A part of an **if** that checks something else, only when everything above it was false |
| Switch | A block that runs the blocks of the case that matches its value |
| Call stack | The functions a stack is inside right now, each inside the one that used it |
| For loop | A loop that goes through a list, with a variable set to each item in turn |
| List | Several values of one type, kept in order |
| Item | One of the values in a list |
| Position | Where an item is in its list, counted from 0. Programmers also call it an index |
| PWM | Switching a pin on and off very fast, and changing how much of the time it's on. Short for pulse-width modulation |
| Servo | A small motor that turns its arm to an angle and holds it |

---

This guide is under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). You can copy, change and share it if you credit Zonk and share your version the same way.
