/** The burn gauges' half circle: the single gauge and the All Sources one share its shape. */
export const G = { w: 240, h: 138, cx: 120, cy: 118, r: 92 };

/** A point on the gauge arc at `f` of the way from the left end (0) to the right end (1). */
export function polar(f: number, r: number): [number, number] {
  const angle = Math.PI * (1 - f);
  return [G.cx + r * Math.cos(angle), G.cy - r * Math.sin(angle)];
}

export function arc(from: number, to: number, r = G.r): string {
  const [x0, y0] = polar(from, r);
  const [x1, y1] = polar(to, r);
  return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${r} ${r} 0 0 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
}
