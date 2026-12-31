import { StringStream } from "@codemirror/language";
import { expect, test } from "vitest";
import { toml } from "../../src/lib/toml";

/** Each part that has a colour. */
function parts(text: string): string[] {
  const state = toml.startState?.(2) as never;
  return text.split("\n").flatMap((line) => {
    const stream = new StringStream(line, 2, 2);
    const found: string[] = [];
    while (!stream.eol()) {
      stream.start = stream.pos;
      const kind = toml.token(stream, state);
      if (kind) found.push(`${kind} ${stream.current()}`);
    }
    return found;
  });
}

test("the parts of a text are told apart", () => {
  expect(parts('[inputs."a b"] # x')).toEqual(['heading [inputs."a b"]', "comment # x"]);
  expect(parts('a.b-1 = "x # \\" y" # z')).toEqual([
    "propertyName a",
    "propertyName b-1",
    'string "x # \\" y"',
    "comment # z",
  ]);
  expect(parts("range = [-1, 0.5]")).toEqual(["propertyName range", "number -1", "number 0.5"]);
  expect(parts("cc = { 7 = 0.8, on = false }")).toEqual([
    "propertyName cc",
    "propertyName 7",
    "number 0.8",
    "propertyName on",
    "bool false",
  ]);
});

test("a value can take several lines", () => {
  expect(parts("a = [\n[1],\n]\n[b]")).toEqual(["propertyName a", "number 1", "heading [b]"]);
  expect(parts('a = """x\ny = 1\n""" # z')).toEqual([
    "propertyName a",
    'string """',
    "string x",
    "string y = 1",
    'string """',
    "comment # z",
  ]);
});

test("what is not finished is no obstacle", () => {
  expect(parts('[inputs\na = "x\nb = 1')).toEqual([
    "heading [inputs",
    "propertyName a",
    'string "x',
    "propertyName b",
    "number 1",
  ]);
});
