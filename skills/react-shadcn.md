# react-shadcn
when: react, shadcn, tailwind, next.js, nextjs, vite, tsx, radix
mcp: shadcn

- Read `components.json`, `package.json` and one existing component: follow those paths, aliases and Tailwind version.
- shadcn is not a library: components are copied into the project. Find them with mcp (server shadcn: `search_items_in_registries`, `view_items_in_registries`, `get_item_examples_from_registries`), then add them with `npx shadcn@latest add name`. This needs the network: the user turns it on with /net.
- Before writing your own, check whether it exists: Button, Dialog, Form, Table, Sheet, Command.
- Colors only through tokens (`bg-background`, `text-muted-foreground`, `border`), never hex values in components. Merge classes with `cn()`.
- Dialog and Sheet always need a title. Use `asChild` when the child is a link.
- State: keep it in the lowest component that uses it. No `useEffect` for values you can compute. Stable `key`s.
- In Next.js use `"use client"` only where state or events are needed. At the end: type check and build.
