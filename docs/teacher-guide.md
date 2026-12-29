# Zonk teacher guide

> **Draft.** Zonk is still being built and isn't ready for a classroom. This guide describes the first version as planned, and details may change.

Zonk is block coding for real buttons, buzzers, lights and sensors, for students aged 10 to 12. Students build programs in a web browser, and the programs run on a Raspberry Pi. You don't need to know how to code to teach with it.

Students have their own [user guide](user-guide.md), written for them to read by themselves. It's in Zonk too: **Lessons**, at the right edge of the editor, shows it one section at a time, and works without the internet.

## What you need

The [starter kit](starter-kit.md) lists the exact parts we use, with links and prices. For each student:

- A Raspberry Pi 4 with its power supply and an SD card
- A Seeed Grove Base HAT, the board with the sockets that sits on top of the Pi
- A Grove LED button, buzzer and ultrasonic distance sensor, with cables
- Optional: a Grove LED, touch sensor, mini PIR motion sensor, relay and temperature and humidity sensor (DHT11), a light sensor, moisture sensor, sound sensor and rotary angle sensor for the analog sockets, a Grove servo, or a Grove RGB LED Ring, RGB LED Stick or WS2813 LED strip, for the PWM socket, and a Grove 16 x 2 LCD or LCD RGB Backlight for an I2C socket. Zonk has blocks for each. Of these, the light sensor, moisture sensor, rotary angle sensor, relay, temperature and humidity sensor, servo and an LCD have been tried on a Pi so far

Only let students switch low-voltage things with the relay, such as a fan or pump on its own battery pack. Never mains power.

The servo only works in the PWM socket, and only after the Pi has restarted once since Zonk was installed: installing turns on the Pi's PWM, which starts with the Pi. Until then its block says to restart. The Pi's headphone jack shares that PWM, so it may go quiet; Zonk's sounds come from the buzzer, not the jack. The Grove servo is made for 4.8 to 6 V and turns at the sockets' 3.3 V with less strength. `zonk test servo PWM` turns it to five places so you can check it.

A Grove LED in the PWM socket can be dimmed with "turn PWM on 50 percent of the time", which needs the Pi's PWM as the servo does. `zonk test dim PWM` shows it dim, brighter, full and off, two seconds each; it should never flicker.

LED rings, sticks and strips use the PWM socket too, so a project can use only one of a servo, a dimmed light and a strip. `sudo zonk test strip PWM 20` lights each of the ring's 20 LEDs in turn, then the whole ring red, green and blue; give it the number of LEDs on yours, such as 10 for the stick or 30 for a short strip. The LEDs take their power from the socket's 3.3 V, so keep the color numbers low when many are lit.
- A computer with a web browser, on the same network as the Pi

Zonk doesn't need the internet once it's installed. Students don't need accounts.

**Check the voltage before buying or plugging in other modules.** The Base HAT gives 3.3 V. Modules that need 5 V don't work in it, and a module that puts a higher voltage on its signal wires can damage the Pi. Some modules come in both kinds. For example, the Grove LCD RGB Backlight works from version 5.0, but version 4.0 and earlier need 5 V. The version is printed on the board.

Put the Base HAT on only when the Pi is turned off and unplugged.

## Before the first lesson

1. **Install Zonk.** This is done in a terminal for now. The Pi needs the 64-bit Raspberry Pi OS based on Debian 13. Download the package from [Releases](https://github.com/optechadam/Zonk/releases), copy it to the Pi, and in the same folder run:

   ```sh
   sudo dpkg -i zonk_0.4.0_arm64.deb
   ```

   Zonk starts right away, and again each time the Pi turns on. To update it, do the same with a newer package. Projects and settings stay, and if you turned Zonk off, it stays off. Zonk runs as a service, so there is no program to open; the [README](../README.md#zonk-runs-as-a-service) says how to look after it.
2. **Name each Pi.** Use names such as `zonk-07`, and put a matching label on it. Turn the Pi off, put its SD card in any computer, and open `zonk/settings.toml`. Take away the `#` in front of the name and change it:

   ```toml
   name = "zonk-07"
   ```

   Students open the editor on the Pi itself at `http://localhost`, in its web browser. Once you let other computers in, in the next step, they can open it from there at the Pi's name, such as `http://zonk-07.local`.
3. **Let students' computers in.** At first, only the Pi itself can open the editor, with no password. To open it from other computers, take away the `#` in front of this line in `/etc/zonk/zonk.toml` on the Pi:

   ```toml
   address = "0.0.0.0"
   ```

   Then run `sudo systemctl restart zonk`. If the file has a mistake in it, Zonk stops and the editor doesn't open. `systemctl status zonk` then says `failed`, and its last lines say what is wrong. Fix the file and run `sudo systemctl restart zonk` again.
4. **Decide on a class code.** Without one, anyone on your network can open, change and delete the projects on that Pi. To ask for a code, use this line in `zonk/settings.toml` on the SD card:

   ```toml
   class_code = "rocket"
   ```

   It keeps classmates out of each other's projects, but it isn't strong security, so don't use a real password. To stop asking, take the line out.
5. **Try one on your school's network.** Some schools block names that end in `.local`. Many school and home networks give each computer a name of their own instead, such as `zonk-07.lan` or `zonk-07.home.arpa`; ask your IT team what yours gives. To open the editor at that name, take away the `#` in front of this line in `/etc/zonk/zonk.toml` and put in the name:

   ```toml
   names = ["zonk-07.lan"]
   ```

   Then run `sudo systemctl restart zonk`. Each Pi needs its own name in its own file. Besides its own name, Zonk answers only to the names in the list, exactly as they are written. If a name has anything in it but letters, numbers, dashes and dots, Zonk stops and says which name. If your network gives no names, students need the Pi's number address, so ask your IT team how to find it.
6. **Make the doorbell** from the user guide on every Pi. It checks the button and the buzzer.

The Pi's name and class code are in a file on the SD card, `zonk/settings.toml`. If you forget a code, put the card in any computer and change it there. Whoever looks after the Pis can change other settings, such as the port, in `/etc/zonk/zonk.toml`.

## If your students know Scratch

Zonk works like Scratch wherever it can. There are no sprites or stage; the parts plugged into the Pi take their place. These things are different:

| In Zonk | In Scratch |
|---|---|
| Variables go back to 0, an empty string or false each time a project starts | Variables keep their last value |
| Dividing by zero stops that stack with a message | The answer is "Infinity" |
| Only stacks with an event block on top can run | Clicking any block runs it |
| A project keeps running after the page is closed | Closing the page stops it |
| Changing what the blocks of a running project do stops it. ZONK! runs the new ones | Changes take effect while it runs |
| ZONK! turns into Stop while the project runs | The green flag and the stop sign are both always there |
| "Play note" uses seconds. Tempo changes tunes only | Notes use beats |
| Every value has a type: number, string or boolean | Values change type without a word |
| Strings are compared exactly, so capitals count | Comparing ignores capitals |
| One "if" block: "+" adds an "else if" and "−" takes the last one off; "+ else" adds the else, which has its own "−" | "if" and "if else" are two blocks, and there is no "else if" |
| A switch runs the case that matches a number or a string, or its default | No switch: students build a row of "if" blocks |
| One compare block and one sum block. Students pick the sign from a dropdown | A block for each sign |
| "whole part of 7 ÷ 2" gives 3, and "remainder of 7 ÷ 2" gives 1 | "floor of (7 / 2)" and "7 mod 2" |
| "print" shows text in the console under the blocks, and "log" keeps it on the Pi with the time | "say" shows a speech bubble |

### Why Zonk has types

In Scratch, `"hello" + 1` gives 1, because text that isn't a number quietly counts as 0. A mistake gives a wrong answer instead of a message, and students never see why.

In Zonk every value has a type that never changes, and each type has its own block shape: round for numbers, square for strings and pointed for booleans. A block only fits a space of its own shape, so most of these mistakes can't be built. Dropping a block where it doesn't fit says why. Turning one type into another always takes a block, such as "as a string" or "as a number", so students see it happen.

These are the real names and the real idea. Python, JavaScript, Java and nearly every other language have numbers, strings and booleans, and students who learn with types find untyped languages easy later.

A good order to teach it in:

1. Shapes first, without the word type: "Round blocks are numbers. They only fit in round holes."
2. Then the names: number, string and boolean, and what each holds.
3. Then turning one into another. The user guide has a doorbell that writes "Pressed 3 times" by joining a string and a number.
4. Then a "find the mistake" activity: blocks that don't fit, and the message that says why.

Two things may surprise students. `"Yes" = "yes"` is false; "in lowercase" fixes it. And `0.1 + 0.2` written as a string is `"0.30000000000000004"`, because computers store most decimals as a number very close to them. That's a real lesson, and "format" rounds it. [types.md](types.md) has the full design.

Projects made before Zonk had types still open. A block that no longer fits is moved beside its old place with a note, and the project runs again once the empty spaces are filled. Projects with the older "if else" block open as the "if" with an else, with the same blocks inside.

### Lists and for loops

A list holds several values of one type, in order, and a "for" loop goes through one. The user guide teaches them in two lessons, "Count with for" and "Keep a list". Python and JavaScript have both, under the same names. Five things are worth knowing before you teach them.

- **A list holds one type.** There are lists of numbers, lists of strings and lists of booleans, and never a mix. A list block has its own shape, with cut corners, and a value of the wrong type doesn't fit its spaces.
- **Positions count from 0.** The first item is item 0, the same as the first LED on the ring, and the last item of a list of five is item 4. Nearly every language counts this way, so students meet it here with a list they can see.
- **The end of "numbers from" is included.** "numbers from 1 to 5" is 1, 2, 3, 4 and 5, the way a student would say it. Python's `range(1, 5)` stops at 4, which trips up beginners. If your students move on to Python, tell them about the difference then.
- **A copy is a copy.** "set backup to scores" makes a second list, and changing one leaves the other alone. A list given to a function is a copy too. In Python and JavaScript both names would point at one list, and a change through one shows through the other. That surprises people for years, so Zonk starts with the simple rule.
- **The loop's variable is an ordinary variable.** Students make it first, with the type of the list's items, and it keeps the last item when the loop ends. Two stacks that run at the same time and share one would change each other's count, so give each loop its own.

A mistake with a list stops that stack with a message. Zonk never makes up a value or wraps around to the other end. These are the ones students meet most:

| What happened | What Zonk says |
|---|---|
| A position past the end of the list | scores has 5 items (0–4), so there's no item 7. |
| A position that isn't a whole number from 0 | There's no item 1.5. Positions are whole numbers: 0, 1, 2 and so on. |
| "position of" a value that isn't in the list | scores doesn't contain 9. Check with contains first. |
| "last item of" an empty list | scores is empty, so there's no last item. Check with "is empty?" first. |
| A loop that keeps adding, past 1,000 items | scores can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it. |
| A value of the wrong type for the list | scores is a list of numbers, so it can't hold "hello". Put a number there instead. |
| A loop variable of the wrong type | scores is a number, and this is a list of strings. Use a string variable in this loop. |
| A "for" with nothing in its first space | This for loop has no variable. Drop a variable block into its first space. |
| A "for" with nothing in its second space | This for loop has no list. Drop a list, or "numbers from", into its second space. |

Each message starts with the name of the student's own variable. The last four show before anything runs, with the block marked. The debugger shows every list with its items and their positions, and marks the item a block just read or changed, so stepping through a loop shows the list being walked.

A project with lists can't be opened by an older Zonk, which says the project was made with a newer one. Update every Pi before a class shares projects.

## Lesson ideas

Each one builds on the last. Times are up to you and your group.

| Project | What students make | What they learn |
|---|---|---|
| Doorbell | Press the button, hear two notes | Events, order of steps |
| Flashing light | A light that blinks in a pattern | Loops, waiting |
| Too close | A beep when something is near | Sensors, if and else, comparing |
| Weather words | The temperature sensor prints "cold", "nice" or "hot" | Else if, checking in order |
| Rock, paper, scissors | A random number from 1 to 3 picks rock, paper or scissors, shown on the screen | Switch, random numbers |
| Parking helper | Beeps that get faster as something gets closer | Math with sensor readings |
| Secret message | A word flashed in Morse code | Codes, patterns, careful work |
| Our song | A song made from an intro, verse and chorus | Breaking a problem into parts |
| Siren with a function | A siren made into a "siren" function, used by two buttons | Functions, inputs, not repeating yourself |
| Reaction game | Press the button as soon as the light turns on | The timer, random numbers, variables |
| Ring chase | A light that runs around the LED ring, then backwards, then two at a time | The for loop, counting from 0, counting in steps |
| Steady sensor | The average of the last ten distance readings, so one odd reading doesn't set off the alarm | Lists, adding and deleting items, going through a list |
| Guess my number | Zonk picks a number, and students type guesses in the console until they get it, with "too high" or "too low" each time | Asking for input, repeat until, comparing |
| Room alarm | An alarm that starts with the Pi | Planning, testing, running without a computer |

**Predict, run, explain.** Before students press ZONK!, ask what they think will happen. Afterward, ask what really happened and why.

**Breakpoints and stepping** are what programmers use in real tools such as Visual Studio Code. Students meet them straight after their first loops, in a lesson with a bug planted in it: a loop meant to add up 1 to 10 prints 45, because its counter starts at 0. Ask the class to guess the answer before anyone runs it. Then let them find the bug with slow motion and a breakpoint before you show them. An off-by-one mistake like this one is among the most common bugs in real programs.

**Teach functions by finding copies.** Start from a project where students built the same blocks twice, such as a siren under two buttons. Ask what they'd have to do to make both sirens faster. Then make a "siren" function, move one copy of the blocks under it, and replace both copies with the siren block. Change the siren once and both buttons change. Next, give it a number input called `times`, and show that the input is a copy: changing `times` inside the function doesn't change the variable that was put in. A function that gives back a value, such as `average`, fits in a space like any number block. Step into a function with the debugger to see its inputs in the call stack, and use Step over to run it all at once.

**Teach lists with something to count.** Start "Keep a list" by asking how many variables a game would need to remember ten scores, and what the blocks would look like for a hundred. Then make one list. Before students run "item 3 of" on a list of three, ask which item they expect: the off-by-one answer is the lesson. Plant the same bug in a ring chase, with "numbers from 1 to 20", and let them find why LED 0 stays dark and nothing lights at the end.

**Measure in cm or inches.** The distance blocks do both, so use whichever fits your math lessons. Comparing the sensor with a ruler makes a good activity on measuring and error.

## Your own lessons

Zonk comes with the lessons in the user guide, and you can add your own as a **pathway**: a set of lessons in tabs, such as one tab for each day of a club. Students choose it at the top of the **Lessons** panel, and its lessons work like the guide's, with samples drawn as blocks, rings around the parts they name, and steps one at a time.

Zonk's source has an example to copy in [`pathways/example`](../pathways/example): a club week with a doorbell, an alarm and a counter. [Pathways](pathways.md) has every detail of the format.

**Write it.** A pathway is a folder of Markdown notes. [Obsidian](https://obsidian.md), a free notes app, shows them laid out much as students will see them: open the folder as a vault. Any text editor works too.

- `Pathway.md`, at the top, gives the pathway's title. It can also give who wrote it, its license and the modules its lessons need, as properties at the start of the note:

  ```yaml
  ---
  title: Club week
  author: Your name
  license: CC BY-SA 4.0
  modules: [buzzer, led_button]
  ---
  ```

- Each folder at the top is a tab, and each note in it is a lesson. A number at the start of a name sets the order and isn't shown, so `1 Sound and buttons` is the first tab. A note with the same name as its folder, such as `1 Sound and buttons/Sound and buttons.md`, is shown at the top of the tab.
- Write block samples as the user guide does, in a `zonk` code block, with the blocks' words and the values in square brackets:

  ````text
  ```zonk
  when button [D16] pressed
    play note [E5] for [0.3] seconds on [D5]
  ```
  ````

- A lesson can bring blocks to start from. Build the project in Zonk, choose it in the list of projects and press **Save to a file**, put the file in the pathway's folder under a name such as `Doorbell.json`, and write `starter: Doorbell.json` in the properties at the start of the lesson's note. The lesson gets a **Start from this project** button, which makes each student a new project of their own from those blocks.
- `[[Doorbell project]]` links to another lesson, and `![[doorbell.png]]` shows a PNG, JPEG or SVG picture from anywhere in the folder. A callout that starts `> [!hint]- Stuck?` stays closed until a student presses it.

**Check it.** `zonk-lessons` checks a pathway on your own computer, with the same rules as the Pi. Download the one for your computer from [Releases](https://github.com/optechadam/Zonk/releases), such as `zonk-lessons-<version>-windows-x86_64.zip`, and unpack it. Most Windows computers and older Macs are x86_64; Macs from 2020 on, and some newer Windows laptops, are Arm. Open a terminal in that folder (on Windows, right-click the folder and choose **Open in Terminal**; on a Mac, use **Terminal** in Utilities) and run:

```sh
./zonk-lessons check week.zip
```

Give the zip or the folder, with its path if it's somewhere else. It lists each problem with its file and line, such as a link to a lesson that isn't there or a sample with words no block has, or says how many tabs and lessons it found. If your samples use module files of your own, add `--modules` and their folder.

A Mac may refuse to open it the first time, because it comes from the internet without Apple's signature. Open **System Settings**, then **Privacy & Security**, and press **Open Anyway** under the message about `zonk-lessons`, then run it again. On a Pi with Zonk, `zonk lessons check week.zip` does the same.

**Load it.** Zip the folder, or use it as it is. Turn the Pi off, put its SD card in any computer, and copy the pathway into `zonk/pathways/`, beside `settings.toml`. Turn the Pi on, and it's in the list at the top of the Lessons panel. A pathway that can't be read isn't in the list, and the **Status** page says why. A zip can be up to 20 MB, with up to 500 files.

**Update or remove it** the same way: replace the zip or folder with the new one, or delete it, then turn the Pi on again. Students' projects don't change.

## Helping a student who is stuck

1. Ask them to read Zonk's message aloud. It says what happened and what to try.
2. Compare the socket name on the block with the one the part is plugged into. This is a good first thing to check.
3. Look at the log together. It shows when the project started and stopped, and any problems. **Keep a copy** saves it as a file.
4. Ask them to test one small piece by itself.
5. Open the **Debugger** and add a breakpoint where things seem to go wrong. Press **Step** and ask them to say what each block will do before it runs. Seeing a variable change, or not change, often shows the mistake.

The **Status** button opens a page that shows every project running on that Pi and the sockets each one uses. You can stop them there. It also lists anything you need to fix, such as a mistake in a settings file.

Some things that can surprise students:

- **One stack stopped but the others are still going.** That's on purpose. The block with the problem is marked.
- **A sensor's stack started again by itself.** When a sensor that was unplugged answers again, its stack restarts from the top.
- **A light stayed on after the blocks finished.** It stays on until they press Stop.
- **The project is still running after they closed the page.** Opening the page again shows it, with ZONK! turned into Stop.
- **A project won't start because another one has the sensor.** Two projects can't share a part. Zonk names the one that has it.

## Saved work

Zonk saves as students work and keeps earlier copies, so closing the page or losing the network shouldn't cost them their project. Deleted projects can be brought back: Zonk keeps the last 20. Projects are stored on the Pi's SD card, so a lost or broken card loses them.

Projects set to **Run when the Pi turns on** start by themselves, using the version last started with ZONK!. **Start order**, at the bottom of the editor, lists them in the order they start, says which ones won't start and why, and lets you take them off. Check it before passing a Pi to another student.

If Zonk ends by surprise twice within a minute, or three times within half an hour, it starts without those projects until half an hour has gone by with no surprise, so that a project can't lock anyone out. The status page says so and names them. Run them one at a time to find the one that causes it.

Removing Zonk with `sudo apt remove zonk` leaves the projects on the card, in `/var/lib/zonk`.

## Privacy

- Projects and logs stay on the Pi. Zonk doesn't send them anywhere.
- Students don't enter a name, email address or password. Ask them not to put personal details in project names or the log.
- Traffic between the browser and the Pi isn't encrypted, so someone with the right tools on the same network could read it.

## Planned for later

- Inputs that share a variable with the stack that used them, and variables that belong to one function only
- Messages from one Pi to another
- A double-click installer

---

This guide is under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). You can copy, change and share it if you credit Zonk and share your version the same way.
