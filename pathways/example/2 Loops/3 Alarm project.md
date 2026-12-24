An alarm goes high, low, high, low, again and again. Put two notes in a forever loop:

```zonk
when started
  forever
    play note [A5] for [0.2] seconds on [D5]
    play note [E5] for [0.2] seconds on [D5]
```

Press **Stop** to make it quiet.

**Try this:** make the alarm start when the button is pressed, and play only 5 times. You need **when button [D16] pressed** from the [[Doorbell project]] and **repeat** from [[Repeat]].

> [!hint]- Stuck?
> Swap **when started** for **when button [D16] pressed**, and **forever** for **repeat** with 5 in it.
