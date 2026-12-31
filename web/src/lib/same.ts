/** The same text for the same content, whatever the order of the keys. */
export const text = (content: unknown): string =>
  JSON.stringify(content, (_, value) =>
    value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => (a < b ? -1 : 1)))
      : value,
  );
export const isSame = (a: unknown, b: unknown) => text(a) === text(b);
