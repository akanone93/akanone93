// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The mark and the wordmark. This is the reference mark (APN: a payment arcs over a border,
 * the dashed line, from the payer's wallet, an open ring, to the merchant's, a solid dot).
 * Each product draws its own glyph on the same construction: a 32x32 accent-strong tile,
 * white strokes of 2.6px with round caps, at most one dashed hairline and one gradient.
 */
import { useId, type ReactNode } from 'react';

export function LogoMark({ size = 24, tile = true, className }: { size?: number; tile?: boolean; className?: string }) {
  const id = useId().replace(/:/g, '');
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden className={className}>
      <defs>
        <linearGradient id={`arc-${id}`} x1="0" x2="1">
          <stop offset="0" stopColor="#a6c8ff" />
          <stop offset="1" stopColor="#ffffff" />
        </linearGradient>
      </defs>
      {tile && <rect width="32" height="32" fill="#0f62fe" />}
      <path d="M16 6.5v19" stroke="#ffffff" strokeOpacity={tile ? 0.45 : 0.35} strokeWidth="1.6" strokeDasharray="2.2 2.2" />
      <path d="M6.5 23.5Q16 3 25.5 23.5" fill="none" stroke={`url(#arc-${id})`} strokeWidth="2.6" strokeLinecap="round" />
      <circle cx="6.5" cy="23.5" r="2.9" fill={tile ? '#0f62fe' : '#161616'} stroke="#ffffff" strokeWidth="2" />
      <circle cx="25.5" cy="23.5" r="3.4" fill="#ffffff" />
    </svg>
  );
}

/** Mark and name, for the header. The product line shows only on very wide screens. */
export function Wordmark({ name, sub, size = 24, mark }: { name: string; sub?: string; size?: number; mark?: ReactNode }) {
  return (
    <span className="flex items-center gap-2.5">
      {mark ?? <LogoMark size={size} />}
      <span className="text-[15px] font-semibold tracking-[0.2px] text-mist-100">{name}</span>
      {sub && <span className="hidden text-sm font-normal text-mist-400 min-[1800px]:inline">{sub}</span>}
    </span>
  );
}
