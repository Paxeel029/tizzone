# animation
when: animation, animated, animate, video, physics, simulation, particles, springs, waves, animazione, animato, animata, fisica, simulazione, particelle, palline, molle, onde

- `draw(t)` must depend only on `t`: the same instant always gives the same picture. Fix randomness once, with a seeded generator.
- Prepare every array before the first call. Check the edges: t=0, the last instant, the change between scenes.
- Color interpolation: compute on numeric r, g, b and round. Never append numbers to a hex string ("#5b8fc7NaN").
- Scenes: a list of `{from, to, draw}` with fades, not a chain of ifs.
- Physics: fixed step (1/120 s) with an accumulator and at most 5 steps per frame. Start from non-zero speeds and start the loop at once: "the simulation does not move" is the most common mistake.
- Circle collisions: separate the overlap first, then exchange impulses only if they are approaching. Many objects: a grid, not all against all.
- Springs and cloth: Verlet integration, 4-8 constraint passes, limit the speed.
- Declare with `let` what you reassign; do not use a `const` above the line that creates it; one function per name.
