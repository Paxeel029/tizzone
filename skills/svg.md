# svg
when: svg, icon, logo, vector illustration, vector, icona, illustrazione vettoriale, vettoriale

- Start from `viewBox` and three planes: background, subject, foreground. One `<g id>` per part, from the farthest to the nearest.
- Draw the subject as big shapes before details: body, head, limbs; then eyes, shadows, lights. Write the key coordinates before composing the paths, so that parts touch.
- Paws or hands holding an object go in a group ABOVE the object.
- Light: a single source. Radial gradient for the glow, shadows on the opposite side, `mix-blend-mode` or low opacity.
- Unique `id`s, quoted attributes, `xmlns="http://www.w3.org/2000/svg"` in `.svg` files (not needed inside HTML), `&` written `&amp;`. One syntax error leaves everything blank.
- Curves with `C` and `Q`, not dozens of segments. Repetitions with `<use>`.
- Icons: 24x24 grid, a single stroke width, `stroke-linecap="round"`, `currentColor`.
