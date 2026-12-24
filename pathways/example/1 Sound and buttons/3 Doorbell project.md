Now make a doorbell: the button in `D16` plays two notes on the buzzer in `D5`.

![[doorbell.svg|The button plugged into D16 and the buzzer into D5]]

**when button [D16] pressed** is in the **Events** drawer. It starts its blocks each time the button is pressed.

```zonk
when button [D16] pressed
  play note [E5] for [0.3] seconds on [D5]
  play note [C5] for [0.5] seconds on [D5]
```

Press **ZONK!**, then press the button. The project keeps waiting for the next press until you press **Stop**.

> [!hint]- Stuck?
> Check the button is in `D16` and the buzzer in `D5`, and that both blocks say those sockets.

**Try this:** make your own doorbell tune, with three or four notes. [[Play a note]] shows how notes work.
