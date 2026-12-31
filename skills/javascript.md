# javascript
when: javascript, typescript, node, .js, .mjs, .ts, npm

- Look at `package.json`: ES modules (`"type":"module"` or `.mjs`) or CommonJS. Do not mix them. Without the network nothing can be installed.
- Check with `node --check file` and `node --test`, which needs no libraries.
- `await` every promise; collect errors, do not swallow them. If several operations can fail, `Promise.allSettled` or `AggregateError`.
- Copy an array before `sort`, `reverse`, `splice` if others use it too. During a loop work on a copy.
- `===`, `Number.isFinite`, `Object.hasOwn`. Dates and time zones: beware of `new Date('2026-01-01')`, which is UTC.
- Clean up timers and listeners.
