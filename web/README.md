# The web page

What `midiweaver web` shows. [The guide](../docs/guides/web.md) tells how to use it, and [the design](../docs/design.md#web-ui) why it is made this way.

It is written with Svelte and TypeScript. `cargo build` does not need it: only the Debian package does.

| Command, in this folder | Does |
|---|---|
| `npm ci --ignore-scripts` | installs the tools, first |
| `npm run build` | makes the page, in `dist` |
| `npm run dev` | serves it at `http://localhost:5173`, and shows each change at once. `midiweaver web` must run too, on its usual port |
| `npm run check` | checks the types |
| `npm test` | tests what the page works out |
| `npm run e2e` | tests it in a browser, with the real server: first `cargo build` and `npm run build` |

To see it from the sources: `cargo run -- web examples/06-scenes --page web/dist`, from the root.

- All that the page says is in `src/languages`, one file for each language: [how to add one](../CONTRIBUTING.md#translate-the-web-page). A new text goes in `en.json` and `fr.json`. If the page completes it, `src/lib/slots.ts` names what it puts there. `npm test` checks all this.
- `tests/demo` is the configuration that the tests show. After changing it, or what the server sends, `UPDATE=1 cargo test -p midiweaver-core --test overview` writes `tests/demo.json` again.
- Playwright needs its own browser, `npx playwright install chromium`, or another one: `CHROMIUM=/usr/bin/chromium npm run e2e`.
- Like for the crates, no package is younger than 7 days: `npm install --before=<date>`. Those in the page itself are listed in `vite.config.ts`, with their licenses. `npm test` refuses a package whose license is not in `tests/unit/licenses.test.ts`.
