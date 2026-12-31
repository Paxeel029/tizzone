# fix
when: error, bug, not working, doesn't work, does not work, fix, broken, freezes, crash, fails, errore, non funziona, correggi, sistema, si blocca, fallisce, aggiusta

- Reproduce the error with a command first. Read the whole message: file, line, type.
- Trace the cause: where does the wrong value come from? Fix it there, not where it shows up.
- One change at a time, the smallest one. Run the same command again after every change.
- If two similar attempts are not enough, the hypothesis is wrong: print the real values and form another one.
- Do not change the tests to make them pass, do not hide the error in an empty `try`.
- At the end run all the tests, and look for the same mistake elsewhere in the code.
