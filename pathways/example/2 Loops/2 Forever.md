**forever** runs the blocks inside it again and again, until you press **Stop**.

```zonk
when started
  forever
    print ["tick"]
    wait [1] seconds
```

Programmers call a loop that never ends by itself an **infinite loop**. Here it's what we want, but remember the wait: without it, the console fills up very fast.
