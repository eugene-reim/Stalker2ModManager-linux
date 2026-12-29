/**
 * Pure scrollbar geometry helpers shared by the mod list overlay and Node
 * tests. Plain ESM; declarations live in mod-list-scroll.d.mts.
 */

export function scrollbarMetrics({ scrollTop, clientHeight, scrollHeight, trackHeight, minThumbHeight = 24 }) {
  if (!(clientHeight > 0) || !(scrollHeight > clientHeight) || !(trackHeight > 0)) {
    return { visible: false, thumbTop: 0, thumbHeight: 0 };
  }
  const maxScrollTop = scrollHeight - clientHeight;
  const clampedScrollTop = Math.min(Math.max(scrollTop, 0), maxScrollTop);
  const thumbHeight = Math.min(
    trackHeight,
    Math.max(minThumbHeight, (clientHeight / scrollHeight) * trackHeight),
  );
  const thumbCenter = ((clampedScrollTop + clientHeight / 2) / scrollHeight) * trackHeight;
  const thumbTop = Math.min(Math.max(thumbCenter - thumbHeight / 2, 0), trackHeight - thumbHeight);
  return { visible: true, thumbTop, thumbHeight };
}

export function markerTop({ rowTop, rowHeight, contentHeight, trackHeight }) {
  if (!(contentHeight > 0) || !(trackHeight > 0)) return 0;
  const rowCenter = rowTop + rowHeight / 2;
  return Math.min(Math.max((rowCenter / contentHeight) * trackHeight, 0), trackHeight);
}

export function scrollTopForRowCenter({ rowTop, rowHeight, clientHeight, scrollHeight }) {
  const maxScrollTop = Math.max(0, scrollHeight - clientHeight);
  const target = rowTop + rowHeight / 2 - clientHeight / 2;
  return Math.min(Math.max(target, 0), maxScrollTop);
}
