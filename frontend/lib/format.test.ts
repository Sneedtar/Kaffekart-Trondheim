import { test } from "node:test";
import assert from "node:assert/strict";
import { formatDistance, formatSize, relativeTime, ageInDays } from "./format.ts";
import { buildQuery } from "./api.ts";

test("formatDistance", () => {
  assert.equal(formatDistance(null), null);
  assert.equal(formatDistance(234), "230 m");
  assert.equal(formatDistance(1530), "1,5 km");
});

test("formatSize", () => {
  assert.equal(formatSize(null), null);
  assert.equal(formatSize(250), "250 ml");
});

test("relativeTime", () => {
  const now = new Date("2026-12-19T12:00:00Z");
  assert.equal(relativeTime("2026-12-19T11:59:50Z", now), "akkurat nå");
  assert.equal(relativeTime("2026-12-19T11:30:00Z", now), "for 30 min siden");
  assert.equal(relativeTime("2026-12-10T12:00:00Z", now), "for 9 dager siden");
  assert.equal(relativeTime("2026-09-01T12:00:00Z", now), "for 3 mnd. siden");
  assert.equal(ageInDays("2026-12-09T12:00:00Z", now), 10);
});

test("buildQuery skips empty values", () => {
  assert.equal(buildQuery({ a: 1, b: "", c: undefined, d: null, e: false, f: true }), "?a=1&f=true");
  assert.equal(buildQuery({}), "");
});
