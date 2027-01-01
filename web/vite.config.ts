import { readFileSync } from "node:fs";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";
import { codes, complete, read } from "./languages.ts";

/** What the page is made of, besides its own code. */
const PARTS = [
  "svelte",
  "esm-env",
  "@fontsource/barlow",
  "@codemirror/commands",
  "@codemirror/language",
  "@codemirror/state",
  "@codemirror/streamparser",
  "@codemirror/view",
  "@lezer/common",
  "@lezer/highlight",
  "@lezer/lr",
  "@marijn/find-cluster-break",
  "crelt",
  "style-mod",
  "w3c-keyname",
];

const licenses = {
  name: "licenses",
  apply: "build" as const,
  generateBundle(this: { emitFile: (file: object) => void }) {
    const texts = PARTS.map((name) => {
      const folder = new URL(`node_modules/${name}/`, import.meta.url);
      const files = ["LICENSE", "LICENSE.md", "license"];
      for (const file of files) {
        try {
          return `${name}\n\n${readFileSync(new URL(file, folder), "utf8").trim()}`;
        } catch {
          // The next name.
        }
      }
      throw new Error(`no license for ${name}`);
    });
    const source = `${texts.join(`\n\n${"-".repeat(72)}\n\n`)}\n`;
    this.emitFile({ type: "asset", fileName: "licenses.txt", source });
  },
};

/** So that the page never has to load a second language. */
const languages = {
  name: "languages",
  enforce: "pre" as const,
  transform(code: string, id: string) {
    if (!/\/src\/languages\/[\w-]+\.json$/.test(id)) return null;
    return { code: JSON.stringify(complete(read("en"), JSON.parse(code))), map: null };
  },
};
const named = codes().map((code) => ({ code, name: read(code).language }));

export default defineConfig({
  plugins: [svelte(), licenses, languages],
  define: { LANGUAGES: JSON.stringify(named.toSorted((a, b) => (a.code < b.code ? -1 : 1))) },
  build: {
    // The page only accepts what comes from its own address, not `data:`.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
  server: {
    // The logo is in `media`, beside this folder.
    fs: { allow: [".", "../media"] },
    // `midiweaver web`, for what the page asks.
    proxy: { "/api": { target: "http://localhost:8080", ws: true } },
  },
  test: { include: ["tests/unit/**/*.test.ts"] },
});
