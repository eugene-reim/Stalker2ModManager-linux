export interface ScrollbarMetricsInput {
  scrollTop: number;
  clientHeight: number;
  scrollHeight: number;
  trackHeight: number;
  minThumbHeight?: number;
}

export interface ScrollbarMetrics {
  visible: boolean;
  thumbTop: number;
  thumbHeight: number;
}

export function scrollbarMetrics(input: ScrollbarMetricsInput): ScrollbarMetrics;

export interface MarkerTopInput {
  rowTop: number;
  rowHeight: number;
  contentHeight: number;
  trackHeight: number;
}

export function markerTop(input: MarkerTopInput): number;

export interface RowCenterScrollInput {
  rowTop: number;
  rowHeight: number;
  clientHeight: number;
  scrollHeight: number;
}

export function scrollTopForRowCenter(input: RowCenterScrollInput): number;
