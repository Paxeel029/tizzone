# website
when: website, site, webpage, page, landing, html, css, portfolio, storefront, homepage, web, sito, pagina, vetrina

- One `index.html` with CSS and JS inside, unless asked otherwise. No fonts, images or libraries from the network: the check runs offline.
- Decide first: who it speaks to, the main action, a palette (background, text, one accent), two typefaces at most with system fallbacks.
- A headline that says what it is and where, not a slogan. Real, specific copy, never "lorem ipsum" or empty phrases.
- Clear hierarchy: one dominant element per screen, generous spacing, lines within 65 characters, body text from 16px up, contrast at least 4.5:1.
- Avoid the template look: no purple gradient, no three identical cards with emoji, not everything centered.
- Phone: `<meta name="viewport">`, grids that collapse, `max-width:100%` on images and tables. At 390px nothing may overflow sideways: beware of fixed widths, `100vw`, long words (`overflow-wrap:anywhere`).
- Forms: a `<label>` for every field, errors next to the field, a visible confirmation, `preventDefault` on submit.
- Put the script at the end of the body. Check that every `getElementById` finds an element that really exists in the page: it is the most common mistake.
- Hover states, visible keyboard focus, `prefers-reduced-motion`.
