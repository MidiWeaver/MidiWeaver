<!-- A text that one changes. It is only loaded for this page. -->
<script lang="ts">
  import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
  import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
  import { Compartment, EditorState } from "@codemirror/state";
  import { Decoration, EditorView, drawSelection, keymap, lineNumbers } from "@codemirror/view";
  import { tags } from "@lezer/highlight";
  import { untrack } from "svelte";
  import { toml } from "../lib/toml";

  interface Props {
    label: string;
    text: string;
    /** The lines where something is wrong, from 1. */
    wrong: number[];
    onedit: (text: string) => void;
  }
  const { label, text, wrong, onedit }: Props = $props();
  let view: EditorView | undefined;
  /** The editor only knows this end of line. */
  const plain = $derived(text.replaceAll("\r\n", "\n"));
  const isWindows = $derived(text.includes("\r\n"));
  const marks = new Compartment();

  const theme = EditorView.theme({
    "&": { fontSize: "15px", color: "var(--ink)", backgroundColor: "var(--card)" },
    "&.cm-focused": { outline: "3px solid var(--focus)", outlineOffset: "2px" },
    ".cm-scroller": { fontFamily: "ui-monospace, Menlo, Consolas, monospace", lineHeight: "1.6" },
    ".cm-content": { padding: "12px 0", minHeight: "50vh", caretColor: "var(--ink)" },
    ".cm-cursor": { borderLeftColor: "var(--ink)", borderLeftWidth: "2px" },
    ".cm-gutters": { color: "var(--tech)", backgroundColor: "var(--card)", border: "0" },
    ".cm-wrong": { backgroundColor: "var(--tint)" },
    ".cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground":
      { backgroundColor: "color-mix(in srgb, var(--focus) 30%, transparent)" },
  });
  const colours = HighlightStyle.define([
    { tag: tags.comment, color: "var(--note)", fontStyle: "italic" },
    { tag: tags.heading, fontWeight: "700" },
    { tag: tags.propertyName, color: "var(--focus)" },
    { tag: tags.string, color: "var(--unipolar)" },
    { tag: [tags.number, tags.bool], color: "var(--selector)" },
  ]);

  const marked = (state: EditorState, lines: number[]) => {
    const real = [...new Set(lines)].filter((line) => line >= 1 && line <= state.doc.lines);
    const line = Decoration.line({ class: "cm-wrong" });
    return EditorView.decorations.of(
      Decoration.set(real.sort((a, b) => a - b).map((at) => line.range(state.doc.line(at).from))),
    );
  };

  function make(host: HTMLElement) {
    // The page only accepts style sheets of its own address, but those that a
    // script makes for a shadow root are not refused.
    const root = host.attachShadow({ mode: "open" });
    const state = EditorState.create({
      doc: untrack(() => plain),
      extensions: [
        lineNumbers(),
        history(),
        drawSelection(),
        EditorView.lineWrapping,
        keymap.of([...defaultKeymap, ...historyKeymap]),
        StreamLanguage.define(toml),
        syntaxHighlighting(colours),
        theme,
        marks.of([]),
        EditorView.contentAttributes.of({ "aria-label": untrack(() => label), spellcheck: "false" }),
        EditorView.updateListener.of((update) => {
          const isTyped = update.transactions.some((each) => each.docChanged && !each.isUserEvent("draft"));
          const now = update.state.doc.toString();
          if (isTyped) onedit(isWindows ? now.replaceAll("\n", "\r\n") : now);
        }),
      ],
    });
    view = new EditorView({ state, parent: root, root });
    return () => {
      view?.destroy();
      view = undefined;
    };
  }

  // Undone, or changed by someone else.
  $effect(() => {
    if (!view || view.state.doc.toString() === plain) return;
    const { doc } = view.state;
    // Only the part that differs, so that the cursor stays where it is.
    const was = doc.toString();
    let from = 0;
    while (from < was.length && was[from] === plain[from]) from++;
    let [to, end] = [was.length, plain.length];
    while (to > from && end > from && was[to - 1] === plain[end - 1]) [to, end] = [to - 1, end - 1];
    view.dispatch({ changes: { from, to, insert: plain.slice(from, end) }, userEvent: "draft" });
  });
  $effect(() => {
    void plain;
    view?.dispatch({ effects: marks.reconfigure(marked(view.state, wrong)) });
  });

  export function show(line: number) {
    if (!view) return;
    const { doc } = view.state;
    const { from } = doc.line(Math.min(Math.max(line, 1), doc.lines));
    view.dispatch({
      selection: { anchor: from },
      effects: EditorView.scrollIntoView(from, { y: "center" }),
    });
    view.focus();
  }
</script>

<div {@attach make}></div>

<style>
  div {
    border-radius: 8px;
    box-shadow: 0 1px 2px rgb(0 0 0 / 22%);
  }
</style>
