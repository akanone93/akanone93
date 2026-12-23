// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { isObject, type Json } from "./use-document.ts";

/** The caching policies, the pagination styles and the error kinds of a mock, as the compiler has them (`data.go`). */
export const CACHE_POLICIES = ["cacheFirst", "networkFirst", "staleWhileRevalidate", "networkOnly"] as const;
export const PAGE_STYLES = ["cursor", "page", "offset"] as const;
export const MOCK_ERRORS = [
  "network",
  "http",
  "timeout",
  "permission",
  "validation",
  "function",
  "cancelled",
  "custom",
] as const;

/** What a new cache keeps an answer for: every policy but `networkOnly` needs a time. */
const TTL_SECONDS = 300;
const PAGE_SIZE = 20;

/** The cache with another policy; one that never reads the cache has nothing else to say. */
export function withCache(cache: unknown, policy: string): Json {
  return policy === "networkOnly" ? { policy } : { ttlSeconds: TTL_SECONDS, ...(isObject(cache) ? cache : {}), policy };
}

/** The settings only one style has, with what most APIs call them. */
const STYLE_SETTINGS: Readonly<Record<string, Json>> = {
  cursor: { cursorParam: "cursor", nextCursor: "nextCursor" },
  page: { pageParam: "page" },
  offset: { offsetParam: "offset" },
};
const OWN: ReadonlySet<string> = new Set(["cursorParam", "nextCursor", "pageParam", "firstPage", "offsetParam"]);

/** The pagination in another style: what every style has stays, what only the old one had goes. */
export function withPagination(pages: unknown, style: string): Json {
  const kept = Object.entries(isObject(pages) ? pages : {}).filter(([key]) => !OWN.has(key));
  return { pageSize: PAGE_SIZE, ...Object.fromEntries(kept), ...STYLE_SETTINGS[style], style };
}
