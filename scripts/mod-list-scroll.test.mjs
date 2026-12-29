import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  markerTop,
  scrollTopForRowCenter,
  scrollbarMetrics,
} from "../src/pages/mod-list-scroll.mjs";

test("scrollbarMetrics hides the overlay when content does not overflow", () => {
  assert.deepEqual(
    scrollbarMetrics({ scrollTop: 0, clientHeight: 400, scrollHeight: 400, trackHeight: 384 }),
    { visible: false, thumbTop: 0, thumbHeight: 0 },
  );
  assert.equal(
    scrollbarMetrics({ scrollTop: 10, clientHeight: 400, scrollHeight: 300, trackHeight: 384 }).visible,
    false,
  );
});

test("scrollbarMetrics maps scroll position to the thumb using content proportion", () => {
  const top = scrollbarMetrics({ scrollTop: 0, clientHeight: 400, scrollHeight: 800, trackHeight: 400 });
  assert.deepEqual(top, { visible: true, thumbTop: 0, thumbHeight: 200 });

  const middle = scrollbarMetrics({ scrollTop: 200, clientHeight: 400, scrollHeight: 800, trackHeight: 400 });
  assert.equal(middle.visible, true);
  assert.equal(middle.thumbHeight, 200);
  assert.equal(middle.thumbTop, 100);

  const bottom = scrollbarMetrics({ scrollTop: 400, clientHeight: 400, scrollHeight: 800, trackHeight: 400 });
  assert.equal(bottom.thumbTop, 200);
  assert.equal(bottom.thumbTop + bottom.thumbHeight, 400);
});

test("scrollbarMetrics clamps scrollTop, track height and minimum thumb height", () => {
  const overscrolled = scrollbarMetrics({ scrollTop: 999, clientHeight: 100, scrollHeight: 1000, trackHeight: 200 });
  assert.equal(overscrolled.thumbHeight, 24, "minimum thumb height keeps tiny content grabbable");
  assert.equal(overscrolled.thumbTop, 176);
  const zeroTrack = scrollbarMetrics({ scrollTop: 0, clientHeight: 100, scrollHeight: 1000, trackHeight: 0 });
  assert.equal(zeroTrack.visible, false);
});

test("marker top and thumb center share the same content-height proportion", () => {
  const rowTop = 200;
  const rowHeight = 40;
  const contentHeight = 800;
  const trackHeight = 400;
  const clientHeight = 400;
  const marker = markerTop({ rowTop, rowHeight, contentHeight, trackHeight });
  assert.ok(Math.abs(marker - 110) < 1e-9, "row center at 220/800 of the content maps to 110px on the track");

  const scrollTop = scrollTopForRowCenter({ rowTop, rowHeight, clientHeight, scrollHeight: contentHeight });
  assert.equal(scrollTop, 20, "centering the row puts its center at the viewport center");
  const metrics = scrollbarMetrics({ scrollTop, clientHeight, scrollHeight: contentHeight, trackHeight });
  assert.equal(metrics.thumbTop + metrics.thumbHeight / 2, marker, "thumb center aligns with the marker");
});

test("scrollTopForRowCenter clamps to the scrollable range", () => {
  assert.equal(scrollTopForRowCenter({ rowTop: 0, rowHeight: 40, clientHeight: 400, scrollHeight: 800 }), 0);
  assert.equal(scrollTopForRowCenter({ rowTop: 760, rowHeight: 40, clientHeight: 400, scrollHeight: 800 }), 400);
  assert.equal(scrollTopForRowCenter({ rowTop: 120, rowHeight: 40, clientHeight: 400, scrollHeight: 400 }), 0);
});

test("markerTop clamps malformed measurements", () => {
  assert.equal(markerTop({ rowTop: 0, rowHeight: 0, contentHeight: 0, trackHeight: 300 }), 0);
  assert.equal(markerTop({ rowTop: 500, rowHeight: 100, contentHeight: 500, trackHeight: 300 }), 300);
  assert.equal(markerTop({ rowTop: -100, rowHeight: 10, contentHeight: 500, trackHeight: 300 }), 0);
});

test("mod-list-scroll module is plain ESM with declarations", () => {
  const logic = readFileSync("src/pages/mod-list-scroll.mjs", "utf8");
  const declarations = readFileSync("src/pages/mod-list-scroll.d.mts", "utf8");
  assert.doesNotMatch(logic, /^\s*(export\s+)?(interface|type)\s/m);
  for (const name of ["scrollbarMetrics", "markerTop", "scrollTopForRowCenter"]) {
    assert.match(logic, new RegExp(`export function ${name}\\b`));
    assert.ok(declarations.includes(name), `mod-list-scroll.d.mts must declare ${name}`);
  }
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  assert.match(page, /from "\.\/mod-list-scroll\.mjs"/);
});
