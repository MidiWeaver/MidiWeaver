/** The colours of a TOML text. The server reads it: this only helps the eye. */
import type { StreamParser } from "@codemirror/language";

interface State {
  /** Of a text on several lines. */
  quote: string | null;
  /** The brackets and braces that are open. */
  depth: number;
  isFirst: boolean;
}

export const toml: StreamParser<State> = {
  name: "toml",
  startState: () => ({ quote: null, depth: 0, isFirst: true }),
  token(stream, state) {
    if (stream.sol()) state.isFirst = true;
    if (state.quote) {
      if (stream.skipTo(state.quote)) {
        stream.match(state.quote);
        state.quote = null;
      } else {
        stream.skipToEnd();
      }
      return "string";
    }
    if (stream.eatSpace()) return null;
    const { isFirst } = state;
    state.isFirst = false;
    if (stream.peek() === "#") {
      stream.skipToEnd();
      return "comment";
    }
    if (isFirst && !state.depth && stream.match(/^\[\[?[^\]#]*\]?\]?/)) return "heading";
    for (const quote of ['"""', "'''"]) {
      if (stream.match(quote)) {
        state.quote = quote;
        return "string";
      }
    }
    if (stream.match(/^(?:[\w-]+|"[^"]*"|'[^']*')(?=(?:\s*\.\s*(?:[\w-]+|"[^"]*"|'[^']*'))*\s*=)/)) {
      return "propertyName";
    }
    if (stream.match(/^(?:"(?:[^"\\]|\\.)*"?|'[^']*'?)/)) return "string";
    if (stream.match(/^(?:true|false)\b/)) return "bool";
    if (stream.match(/^[+-]?\d[\w.+-]*/)) return "number";
    const next = stream.next();
    if (next === "[" || next === "{") state.depth++;
    if (next === "]" || next === "}") state.depth = Math.max(0, state.depth - 1);
    return null;
  },
};
