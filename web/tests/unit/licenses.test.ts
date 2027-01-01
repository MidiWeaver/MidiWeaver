import { readFileSync } from "node:fs";
import { expect, test } from "vitest";

/** What the GPL-3.0 accepts, next to it or in the page itself. */
const ACCEPTED = ["MIT", "ISC", "Apache-2.0", "BSD-3-Clause", "MPL-2.0", "OFL-1.1"];

test("the license of each package is accepted", () => {
  const lock: { packages: Record<string, { license?: string }> } = JSON.parse(
    readFileSync("package-lock.json", "utf8"),
  );
  const packages = Object.entries(lock.packages).filter(([path]) => path !== "");
  expect(packages.length).toBeGreaterThan(50);
  const others = packages.filter(([, { license }]) => !ACCEPTED.includes(license ?? ""));
  expect(others.map(([path, { license }]) => `${path}: ${license ?? "no license"}`)).toEqual([]);
});
