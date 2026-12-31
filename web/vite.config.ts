import { readFileSync } from "node:fs";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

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

export default defineConfig({
  plugins: [svelte(), licenses],
  build: {
    // The page only accepts what comes from its own address, not `data:`.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
  server: {
    // `midiweaver web`, for what the page asks.
    proxy: { "/api": { target: "http://localhost:8080", ws: true } },
  },
  test: { include: ["tests/unit/**/*.test.ts"] },
});
