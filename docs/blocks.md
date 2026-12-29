# Baseline blocks

What Zonk takes from Scratch, what it leaves out, and why. The survey covers every block in the default palettes of Scratch 3 and TurboWarp, plus Scratch's Music extension, read from their source code in December 2026. TurboWarp's default palette adds only `while` and an `online?` block that Scratch's newer editor also has.

Status: built. Every block here is in the editor, apart from those under [Later, without sprites](#later-without-sprites) and the thermal camera.

## First version

| Category | Block | Scratch equivalent |
|---|---|---|
| Events | when started | when flag clicked |
| Events | when I receive [message] | same |
| Events | broadcast [message] | same |
| Events | broadcast [message] and wait | same (**added**) |
| Events | when button [D16] pressed | when key pressed |
| Events | when distance [D22] is less than [20] [cm, inches] | when [timer] > |
| Control | wait [1] seconds | same |
| Control | wait until < > | same |
| Control | repeat [10] | same |
| Control | for (variable) in (list) | none (**added**). Runs its blocks once for each item, with the variable set to it. Both spaces start empty: a variable's block is dropped in the first and a list in the second. The variable is made first, and has the type of the list's items. Count with "numbers from" |
| Control | repeat [while, until] < > | repeat until ("while" **added**) |
| Control | forever | same, but blocks can go under it, for "stop this loop" |
| Control | if, with + for else if and "+ else" for else | if, if/else ("else if" **added**). "+" adds an "else if" and "−" takes the last one off; "+ else" adds the else, and its own "−" takes it off |
| Control | switch, with case and default | none (**added**). "+" adds a case and "−" takes the last one off; "+ default" adds the default, and its own "−" takes it off |
| Control | stop [this stack, this loop, other stacks, everything] | stop [this script, other scripts, all] ("other stacks" and "this loop" **added**) |
| Operators | [number] + [number], with + − × ÷ in its dropdown | + − × ÷ as four blocks |
| Operators | remainder of [ ] ÷ [ ] | mod (**added**) |
| Operators | whole part of [ ] ÷ [ ] | none (**added**) |
| Operators | round [ ] | same (**added**) |
| Operators | random number from [1] to [10] | pick random |
| Operators | [number] as a string | none (**added**) |
| Operators | format [2.675] with [2] decimal places | none (**added**) |
| Operators, under "Strings" | [string] + [string] | join |
| Operators, under "Strings" | [string] × [number] | none (**added**) |
| Operators, under "Strings" | length of [string] | same |
| Operators, under "Strings" | [string] in lowercase | none (**added**) |
| Operators, under "Strings" | [string] as a number | none (**added**) |
| Logic | true or false, picked from its dropdown | none (**added**) |
| Logic | [number] < [number], with < ≤ = ≠ ≥ > in its dropdown | < = > as three blocks ("≤", "≠" and "≥" **added**) |
| Logic | and, or, not | same |
| Logic | [string] contains [string] | same |
| Logic | is [string] a number? | none (**added**) |
| Logic | [boolean] as a string | none (**added**) |
| Variables, under "Print and log" | print [ ] | say (**added**) |
| Variables, under "Print and log" | log [ ] | none (**added**) |
| Variables, under "Print and log" | ask [ ], ask for a number [ ] | ask and wait, answer (**changed**: one block gives the answer, typed) |
| Variables | set, change, read | same |
| Sensors | timer, reset timer | same (**added**) |
| Sensors | button [D16] pressed? | key pressed? |
| Sensors | distance [D22] in [cm, inches] | distance to |
| Sound | play note [C4] for [0.25] seconds on [D5] | Music: play note for beats |
| Sound | start tone [440] Hz on [D5], stop buzzer [D5] | none |
| Sound | play tune [chorus] on [D5] | none (**added**) |
| Sound | set tempo to [120] beats per minute | Music: set tempo (**added**) |
| Sound | play Morse [... --- ...] on [D5] | none (**added**) |
| Lights | turn button light [D16] [on] | none |
| Sound | set Morse dot to [0.15] seconds | none (**added**) |
| Lights | flash Morse [... --- ...] on [D16] | none (**added**) |
| Functions | **Make a function** button | Make a Block |
| Functions | function [blink] (times) gives (number), each input and the answer drawn in its type's shape | define (gives a value: **added**) |
| Functions | call [blink] [times] [3], in a stack for any function, or in a space for what it gives back | the custom block (giving a value: **added**) |
| Functions, inside a function | [times] | the input's reporter |
| Functions, inside a function | set [times] to [ ], change [times] by [1] | none (**added**) |
| Functions, inside a function | return [ ], and return with no space | none (**added**) |
| Lists | list of [numbers] [0] | none (**added**). One block: its menu picks numbers, strings or booleans. It starts with one space; "+" adds a space and "−" takes the last one off. With no spaces it is the empty list |
| Lists | add [ ] to [list variable] | add to list |
| Lists | item [0] of (list) | item of list (**changed**: positions count from 0) |
| Lists | replace item [0] of [list variable] with [ ] | replace item of list |
| Lists | delete item [0] of [list variable], delete all of [list variable] | delete of list, delete all of list |
| Lists | length of (list) | length of list |
| Lists | (list) is empty? | none (**added**) |
| Lists | (list) contains [ ]? | list contains |
| Lists | numbers from [0] to [9], with "+ by" for the step | none (**added**). The last number is included |
| Lists, under "More with lists" | (list) + (list) | none (**added**). A new list. Both lists hold the same type |
| Lists, under "More with lists" | remove [ ] from [list variable] | none (**added**). Takes out every match, and no match is fine |
| Lists, under "More with lists" | insert [ ] at [0] of [list variable] | insert at of list (**changed**: positions count from 0). The position can be the length, which adds at the end |
| Lists, under "More with lists" | position of [ ] in (list) | item # of in list (**changed**: counts from 0, and stops the stack when the value isn't there, so check with "contains" first) |
| Lists, under "More with lists" | last item of (list), random item of (list) | item (last) of, item (random) of. An empty list stops the stack |
| Lists, under "Strings and lists" | split [red,green,blue] by [,] | none (**added**). Gives a list of strings. An empty separator gives each letter |
| Lists, under "Strings and lists" | join (list) with [, ] | none (**added**). Gives one string, with any list type |
| Lists, under "Strings and lists" | letters of [hello] | none (**added**). Gives a list of strings |
| Lists, under "Number lists and order" | sum of (list) | none (**added**). A list of numbers. An empty list gives 0 |
| Lists, under "Number lists and order" | average of (list), smallest of (list), largest of (list) | none (**added**). A list of numbers. An empty list stops the stack |
| Lists, under "Number lists and order" | sort (list) [up, down] | none (**added**). A new list, of numbers or of strings, in the order "<" gives |
| Lists, under "Number lists and order" | reverse (list) | none (**added**). A new list, of any type |
| Operators, under "Strings" | letter [0] of [hello] | letter of (**changed**: positions count from 0). A position the string doesn't reach stops the stack |

The added blocks are cheap and unlock common lessons: the timer makes reaction games possible, "broadcast and wait" puts parts of a song in order, remainder and round cover "every third time" and whole-number readings, and whole part shares things out evenly. "else if" and the switch choose between many things without nesting one "if" inside another. "print" shows what a project is doing while it runs, in the console under the blocks. "log" keeps a record on the Pi, with the time, so kids can see what their code was doing even when no one was watching.

The Operators drawer is Scratch's name for it too. Logic holds the blocks that give true or false. "print" and "log" are at the top of the Variables drawer, so a long list of variables never pushes them out of sight.

Every value has a type: number, string or boolean. Each type has its own block shape, and a block only fits a space of its type. The conversion blocks turn one type into another, so nothing changes type without a block. [types.md](types.md) explains why and how.

Every hardware block has a dropdown for the socket it is plugged into. A new block starts on the board's first socket of its kind: `D5` for digital parts, `A0` for analog parts and `I2C` for screens. The sockets in these tables are examples.

A list holds values of one type, in order, and its blocks have a shape of their own: a box with its corners cut off. Positions count from 0, as in most languages. The blocks that change a list name a list variable; the ones that read a list take any list. [lists.md](lists.md) explains how they work.

Functions are Scratch's "My Blocks" under their real name. Each input has a type, and a function can give back a value of one type, so it fits in a space like any value block. An input is a copy of what was put in, and a function can change its own copy. [functions.md](functions.md) explains how they work.

### Tunes

A tune is a named section of a song, such as `verse` or `chorus`. Kids draw it on a grid: up is higher, right is later, and a longer bar is a longer note. Empty squares are rests. A Play button plays it on the Pi while they edit.

```zonk
when started
  set tempo to [120] beats per minute
  play tune [intro] on [D5]
  repeat [2]
      play tune [verse] on [D5]
      play tune [chorus] on [D5]
```

- Changing a tune changes it everywhere it is played.
- The block waits until the tune ends, and the next one starts exactly on the beat, so loops have no gap.
- Each square is half a beat. A tune is up to 64 beats, from C3 to C7, and a project has up to 50 tunes.
- A buzzer plays one note at a time, so the grid allows one note in each column. Two buzzers and two scripts can play harmony.
- Behind the grid a tune is text, such as `E4:1 G4:1 C4:1.5 D4:0.5 E4:4`, with beats after the colon and `R` for a rest. It can be copied and pasted.

### Morse code

Kids work out the dots and dashes. Zonk handles the timing.

| They type | It means | Length |
|---|---|---|
| `.` | Dot | 1 unit |
| `-` | Dash | 3 units |
| space | Next letter | 3 units of silence |
| `/` | Next word | 7 units of silence |

- One unit of silence between the dots and dashes of a letter is added for them.
- One unit is 0.15 seconds to start with. "set Morse dot to [0.15] seconds" changes it.
- The block shows what the code spells, so `... --- ...` shows "SOS". A pattern that isn't a letter or number shows "?", and still plays.
- It ends with the gap between words, so repeating it sounds right.
- The editor has Dot, Dash, Next letter and Next word buttons. Typing works too, and the "…" and "—" that some devices type by themselves are read as three dots and two dashes.

## More parts

Each comes with Zonk as a module file. They work in the tests. A person has tried these on a Pi from their blocks: the LED, the relay, the servo, an LCD screen, the light, moisture and knob sensors, and the temperature and humidity sensor. The others haven't been tried on a Pi yet. [Tried on a Pi](architecture.md#tried-on-a-pi) has the details.

| Drawer | Block | Part |
|---|---|---|
| Events | when touch sensor [D5] touched | Grove touch sensor |
| Events | when motion sensor [D18] sees movement | Grove mini PIR motion sensor |
| Sensors | touch sensor [D5] touched? | Grove touch sensor |
| Sensors | motion sensor [D18] sees movement? | Grove mini PIR motion sensor |
| Lights | turn LED [D24] [on], LED [D24] on? | Grove LED |
| Lights | button light [D16] on? | Grove LED button |
| Lights | flash Morse [... --- ...] on LED [D24] | Grove LED |
| Motion | turn relay [D26] [on], relay [D26] on? | Grove relay |
| Motion | turn servo [PWM] to [90] degrees, servo [PWM] angle | Grove servo |
| Lights | turn [PWM] on [50] percent of the time | Anything in the PWM socket that can be switched very fast, such as a Grove LED |
| Lights | set LED strip [PWM] LED [0] to red [0] green [128] blue [255], set all of LED strip [PWM] to red [0] green [128] blue [255], turn LED strip [PWM] off | Any strip of WS2813 LEDs up to 255 long: the Grove RGB LED Ring (20 LEDs), RGB LED Stick and WS2813 strips |
| Events | when light level [A0] [>, <] [50] | Grove light sensor |
| Events | when moisture level [A2] [>, <] [50] | Grove moisture sensor |
| Events | when sound level [A4] [>, <] [50] | Grove sound sensor |
| Events | when knob [A6] [>, <] [50] | Grove rotary angle sensor |
| Sensors | light level [A0], moisture level [A2], sound level [A4], knob [A6] position | The same four |
| Sensors | temperature [D5] in [°C], humidity [D5] | Grove temperature and humidity sensor (DHT11) |
| Sensors | read digital [D5] | Anything in a digital socket |
| Sensors | read analog [A0] | Anything in an analog socket |
| Screen | show [hello] on screen [I2C] line [1], clear screen [I2C] | Grove 16 x 2 LCD, white on blue |
| Screen | show [hello] on color screen [I2C] line [1], clear color screen [I2C] | Grove LCD RGB Backlight |
| Screen | set color screen [I2C] light to red [0] green [128] blue [255] | Grove LCD RGB Backlight |

The relay is in Motion because in class it mostly switches a fan, a pump or a motor. The servo is in Motion too.

"read digital" and "read analog" read a socket whatever is plugged in, for a part Zonk has no blocks for, and to show what a sensor really sends. "read digital" reads the first pin, pulled down, so it is false when nothing is plugged in. "read analog" gives 0 to 100 like the other analog blocks. Each takes its socket like any part, so it can't share one with another block in the project.

"on?" blocks read the pin back from the Pi, for every light and relay. They say whether the pin is on, not whether the part did anything.

The servo only fits the PWM socket, where the Pi's own PWM sends it a steady pulse without a thread timing it, so it doesn't twitch when the Pi is busy. "turn servo" takes a number of degrees from 0 to 180; past either end it goes to that end, like color numbers past 255, and the console says so once for each block in a run: "The servo turns from 0 to 180 degrees, so it went to 180 instead of 270." The number is where the arm points, not how far it turns. It doesn't wait for the arm to arrive. The arm is limp until the first turn, holds its angle until the project ends, then goes limp again. "servo angle" gives the angle the servo was last told in this run, to one decimal place, because a hobby servo has no wire that says where its arm is. Asked before the first turn, it stops the stack with "I don't know which way the servo points yet." The Grove servo is made for 4.8 to 6 V and turns at the sockets' 3.3 V too, with less strength.

"turn [PWM] on [50] percent of the time" is PWM by its real name: pulse-width modulation. The Pi's PWM switches the socket's pin on and off a thousand times a second, and the number says how much of each time it is on, so an LED on the socket looks dimmer at 10 than at 100 and never flickers. 0 is off and 100 is on all the time; past either end it goes to that end, and the console says so once for each block in a run: "A socket can be on from 0 to 100 percent of the time, so it went to 100 instead of 150." It stays as set until the project ends, then goes off. Only the PWM socket has it, because the other sockets would need a thread to time each pulse, which flickers on a busy Pi. It takes the socket like any part, so a project can't use it and a servo or an LED strip together. Not tried on a Pi yet.

One set of LED strip blocks works for the ring, the stick and the strips, which all take their colors the same way. A strip only fits the PWM socket, because its colors go down one wire as pulses too short for anything but the Pi's PWM to time. Its LEDs are numbered from 0, starting at the end the cable plugs into, as the hardware and most code count, so a ring's are 0 to 19. "set LED strip LED" takes any number block, so a loop with a variable can light them one after another. Each LED keeps its color until it is set again. The blocks don't know how long the strip is: a number past its end lights nothing, as on the real hardware, and "set all" and "turn off" reach every LED there is. A number that isn't a whole number from 0 to 254 stops the stack with "The LEDs on PWM are numbered 0 to 254, so there's no LED 300." Color numbers run from 0 to 255, as on the color screen. The strip goes dark when the project ends. The LEDs are made for 5 V and may be dimmer at the sockets' 3.3 V, and a long strip lit brightly needs more power than a socket has.

A screen shows two lines of 16 letters. "show" takes any type, like "print", so a number or true or false fits without a conversion block. Text longer than the line is cut off, and letters the screen doesn't have show as "?", except "°", which it has. Each color number runs from 0 to 255, so kids mix red, green and blue the way a real screen does. The plain screen's light is always on, so it has no color block. The two screens have different words on their blocks, so a block always says which screen it is for. Only one screen can be plugged in at a time, because both answer at the same I2C address.

The four analog parts go in the A sockets, and their blocks only offer those. Each gives a whole number from 0 to 100. Each has one "when" block with a choice of `>` or `<`, like the comparison blocks, in place of separate "goes above" and "goes below" blocks; projects that have those still open and run. It starts when the level crosses the number, or straight away if the level is already past it when the project starts, then again only after it has gone at least 2 back past it, so a level that wobbles near the line doesn't start the stack over and over.

The temperature and humidity sensor goes in a D socket. "temperature" offers °C or °F and gives one decimal place; "humidity" gives a whole number from 0 to 100, in percent. The sensor measures about once every two seconds, so a reading can be up to two seconds old. It has no event blocks yet: a "forever" with an "if" does the same job, and shows kids how an event works inside.

## Sensor and output blocks to follow

| Module | Blocks | Needs |
|---|---|---|
| Simple I2C sensors | value, when above, when below | The I2C driver, then a module file each |
| LED strip | set one light, set all, turn off | The LED chain driver |
| Thermal camera | hottest, coldest and middle temperature | Its own driver. Later |

## Later, without sprites

| Blocks | Why not now |
|---|---|
| Network messages: send [message] with [value] to [Pi or team], when I get [message] from the network, network value, who sent it | Planned for a later revision. The engine has a place for them from the start. |
| Web requests: get [web address], [name] from the web answer, send [value] to [web address] | Planned for a later revision. Needs internet and a teacher's list of allowed websites. |
| letter of | Little use at first, even with a screen. |
| abs, floor, square root, sin and the rest | Rare at ages 10 to 12. |
| key pressed, mouse | Need a browser, so they can't work in a project that starts with the Pi. |
| Current time and date | The Pi 4 has no clock battery, so the time is wrong without internet. |

## With sprites

All of Motion and Looks, clones, "when this sprite clicked", "when backdrop switches", touching, and dragging.

## Not planned

| Blocks | Why |
|---|---|
| Recorded sounds, sound effects, volume | The buzzer can't play them. |
| Loudness | There is no microphone. |
| username, online? | Privacy, and Zonk works offline. |
| for, counting from one number to another, as its own block | "for (variable) in (list)" with "numbers from [0] to [9]" counts, and loops over any other list the same way. One loop, not two. Decided 2026-12-23, replacing the choice of 2026-12-19 to leave "for" out. |
| next pass (`continue`) | Rarely needed at this age. An "if" around the rest of the loop does the same. |

## How blocks behave

Zonk follows Scratch unless this table says otherwise, so what kids already know still works.

| Situation | Behavior |
|---|---|
| "when started" or "when I receive" fires while its script is running | The script restarts from the top |
| A button or distance event fires while its script is running | Ignored |
| "when distance is less than" | Fires once on crossing the line, or straight away if something is already that close when the project starts, then again only after the distance has gone at least 2 cm back above it. A button held down at the start isn't a press, though: it has to be let go first. "Above" and "below" events on other sensors work the same way |
| A project starts | **Differs.** Every number variable is 0, every string is empty and every boolean is false, so a project behaves the same each time. Scratch keeps the old values |
| A script starts again while the project is running | Variables keep their values |
| "stop this loop" | **Zonk only.** Leaves the closest loop around it, like `break`. Inside a function it only leaves loops in that function. Outside a loop, the project doesn't run and the block is marked |
| repeat while, repeat until | Check before each pass, so neither runs what is inside if it's already done. Lua's and Pascal's "repeat until" check after |
| One script stops because of a problem | The others keep going, and the block with the problem is marked |
| A button is already held down when the project starts | Doesn't fire until it is released and pressed again |
| A value of the wrong type | **Differs.** It doesn't fit, so it can't be built. Scratch changes it without a word |
| A string used as a number | **Differs.** Only "as a number" does it, and a string that isn't a number stops the script with a message. Scratch counts it as 0 |
| Comparing | **Differs.** Both sides have the same type. Strings are compared exactly, so capitals count, and <, ≤, ≥ and > put them in the order of their letters' codes, as Python does: every capital comes before every small letter. Scratch ignores capitals |
| <, ≤, ≥ or > with booleans | Not allowed. = and ≠ work |
| A number written as a string | The way Python writes it: `3`, `2.5`, `0.30000000000000004`, `1e+16`. "format" sets the decimal places |
| format | Rounds halves away from zero, as taught in school, so 2.675 to 2 places is "2.68" |
| A string × a fraction | Rounded down. 0 or less gives an empty string |
| Random between two whole numbers | A whole number, both ends included |
| Remainder | Takes the sign of the divisor, as in Scratch |
| Whole part | Rounded down, as Python's `//` does, so it fits with the remainder: −7 ÷ 2 has whole part −4 and remainder 1 |
| repeat with a fraction | Rounded |
| A negative wait | No wait |
| Dividing by zero, or its remainder or whole part | **Differs.** The script stops and says "I can't divide by zero." Scratch gives "Infinity" |
| Loose blocks, with no event block on top | Ignored |
| A function nothing uses | Ignored, even if it isn't finished |
| A function that uses itself | Allowed. More than 100 functions running inside each other stops that stack with a message |
| "stop this script" inside a function | Stops the whole stack, not only the function |
| Two sounds on one buzzer | The newest wins |
| A light is on when the scripts end | It stays on until Stop |
| A sensor is missing or has failed | **Zonk only.** The script stops and the message names the socket. It starts again when the sensor answers |
| Nothing in range | Distance is 350 cm, the same as the furthest reading |
| Distance in inches | The reading in cm divided by 2.54. Each block has its own choice, so both can be used in one project |
| Tempo | Changes tunes only. "Play note" and Morse code are in seconds |

A block works out its spaces in the order it shows them, left to right. It shows when a space does something, such as asking a question: the left one asks first.

## Allowed values

Anything outside these ranges is moved to the nearest allowed value, so a typing slip can't freeze or crash a project.

| Value | Range |
|---|---|
| Tone | 20 to 5,000 Hz |
| Note length | 0 to 60 seconds |
| Wait | 0 seconds to 1 day |
| Tempo | 20 to 500 beats per minute |
| Morse dot | 0.05 to 1 second |
| Morse text | 200 characters |
| Distance to compare with | 0 to 350 cm, or 0 to 137.8 inches. The number box follows the unit picked on the block, so picking inches moves a bigger number down to 137.8 |
| Log text and printed text | 200 characters a line |
| Decimal places in "format" | 0 to 10 |

A text block holds 200 letters at most. One with more is a mistake shown on that block before the project runs, not cut short: make it shorter, or join two strings.

One limit stops the script instead: a string longer than 10,000 letters, such as `"ha" × 1000000000`, stops it with a message, so it can't fill the Pi's memory.
