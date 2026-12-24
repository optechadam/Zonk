Count how many times the button is pressed. Make a number variable called `presses` first.

```zonk
when button [D16] pressed
  change [presses] by [1]
  print [presses]
  if presses = [10] then
    play note [C6] for [0.5] seconds on [D5]
```

Each press prints the new count. On the tenth press the buzzer plays a high note.

**Try this:** play the note on every fifth press instead. Look for **remainder** in the **Operators** drawer.
