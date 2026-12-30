// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** A file goes unread: its length, its digest and its parts, never a line of it (PRT-540). */
import type { Record_ } from '@wallet/portal-kit/engine/wire';

/** 768 KiB of a file are 1 MiB in Base64, which is the most of a part. */
export const PART = 768 * 1024;

export async function partsOf(bytes: Uint8Array<ArrayBuffer>, kind: string, mediaType: string): Promise<Record_[]> {
  if (bytes.length === 0) return [];
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  const sha256 = [...digest].map((b) => b.toString(16).padStart(2, '0')).join('');
  const head = { kind, mediaType, sizeBytes: String(bytes.length), sha256 };
  return Array.from({ length: Math.ceil(bytes.length / PART) }, (_, position) => {
    const slice = bytes.subarray(position * PART, (position + 1) * PART);
    let binary = '';
    for (const byte of slice) binary += String.fromCharCode(byte);
    return { position, content: btoa(binary), ...(position === 0 ? { head } : {}) };
  });
}
