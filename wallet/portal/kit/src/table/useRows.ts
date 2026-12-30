// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { type RefObject, useEffect, useLayoutEffect, useState } from 'react';

/** True while the table layout is shown. A long list draws only one of the two layouts. */
export function useWide() {
  const [wide, setWide] = useState(() => window.matchMedia('(min-width: 768px)').matches);
  useEffect(() => {
    const m = window.matchMedia('(min-width: 768px)');
    const f = () => setWide(m.matches);
    m.addEventListener('change', f);
    return () => m.removeEventListener('change', f);
  }, []);
  return wide;
}

/** Which rows of a long table are near the screen. Listens to every scroll container above the table. */
export function useRowsInView(
  body: RefObject<HTMLTableSectionElement | null>,
  count: number,
  height: number,
  on: boolean,
) {
  const [range, setRange] = useState({ from: 0, to: 60 });
  useLayoutEffect(() => {
    if (!on) return;
    let frame = 0;
    const measure = () => {
      frame = 0;
      const top = body.current?.getBoundingClientRect().top;
      if (top === undefined) return;
      // Steps of ten rows: the page is drawn again only when a step is passed.
      const first = Math.max(0, Math.floor(-top / height / 10) * 10 - 20);
      const from = Math.min(first, Math.max(0, count - 40));
      const to = Math.min(count, from + Math.ceil(window.innerHeight / height / 10) * 10 + 50);
      setRange((r) => (r.from === from && r.to === to ? r : { from, to }));
    };
    const f = () => (frame ||= requestAnimationFrame(measure));
    measure();
    document.addEventListener('scroll', f, { capture: true, passive: true });
    window.addEventListener('resize', f);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener('scroll', f, { capture: true });
      window.removeEventListener('resize', f);
    };
  }, [body, count, height, on]);
  return on ? range : { from: 0, to: count };
}
