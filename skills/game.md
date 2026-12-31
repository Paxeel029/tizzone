# game
when: game, videogame, minigame, canvas, levels, score, platformer, arcade, gioco, videogioco, minigioco, livelli, punteggio, platform

- One HTML file. Explicit states: `title`, `play`, `pause`, `over`. Start with Space, Enter, click and touch.
- Structure: constants, state, input, `update(dt)`, `draw()`, loop. Write a minimal version that runs first, then add the rest one piece at a time, trying each.
- Loop: `dt=Math.min((now-last)/1000,0.033)`. Multiply every movement by `dt`. Only one active `requestAnimationFrame`: do not start another on restart.
- Create ALL state (player, enemies, background) before the first `draw()`: "Cannot read properties of undefined (reading 'x')" almost always starts here. The title screen must work before a match exists.
- Input: a set of pressed keys by `e.code`; `preventDefault` on Space and arrows; clear it when the window loses focus.
- When removing items from an array, walk it backwards or use `filter`.
- Random content must always be beatable: compute the maximum jump and stay below it.
- Immediate feedback: WebAudio sound created on the first click, short particles, a light shake. Cap the number of particles.
- High score in `localStorage` inside `try`. Restart without reloading the page.
- Keep the code under 700 lines: a few polished elements beat many rough ones.
