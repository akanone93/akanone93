// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import type { AuditEntry, ListAuditEntriesResponse } from "@plux/api";

/** The server-side filter of the audit list: equalities on action and target (the filter language has no others). */
export function serverFilter(action: string | undefined, resource: string | undefined): string {
  const clause = (key: string, value: string | undefined) =>
    value === undefined || value === "" ? [] : [`${key} = "${value.replaceAll('"', "")}"`];
  return [...clause("action", action), ...clause("target_id", resource)].join(" AND ");
}

/** Whether an entry lies in the date range (inclusive, whole days) and names the actor; the server cannot filter these. */
export function keepEntry(
  e: Pick<AuditEntry, "time" | "actor">,
  from: string | undefined,
  to: string | undefined,
  actor: string | undefined,
): boolean {
  const at = e.time === undefined ? undefined : timestampDate(e.time).getTime();
  const start = from === undefined || from === "" ? undefined : Date.parse(from);
  const end = to === undefined || to === "" ? undefined : Date.parse(to) + 86_400_000;
  if (at !== undefined && ((start !== undefined && at < start) || (end !== undefined && at >= end))) {
    return false;
  }
  const who = `${e.actor?.display ?? ""} ${e.actor?.id ?? ""}`.toLowerCase();
  return actor === undefined || actor === "" || who.includes(actor.toLowerCase());
}

/** A stretch of the audit log, newest first: the entries that match, and where the next stretch begins. */
export interface AuditStretch {
  readonly entries: readonly AuditEntry[];
  /** The token of the first page not read; undefined once the log or the date range has ended. */
  readonly next: string | undefined;
  /** Whether reading stopped at `maxPages`, so that older entries may match too. */
  readonly cut: boolean;
}

/**
 * Reads the log page by page from `start` until `wanted` entries match, the entries are older than `from`, or the log
 * ends (SEC-140). The server cannot filter on the date or the actor, so a match may lie many pages back; `maxPages`
 * bounds one search, and `cut` says that it ended there.
 */
export async function readStretch({
  read,
  keep,
  from,
  start,
  wanted,
  maxPages,
}: {
  readonly read: (pageToken: string) => Promise<ListAuditEntriesResponse>;
  readonly keep: (entry: AuditEntry) => boolean;
  readonly from: string | undefined;
  readonly start: string;
  readonly wanted: number;
  readonly maxPages: number;
}): Promise<AuditStretch> {
  const entries: AuditEntry[] = [];
  let token = start;
  for (let pages = 0; pages < maxPages; pages++) {
    const page = await read(token);
    entries.push(...page.entries.filter(keep));
    token = page.page?.nextPageToken ?? "";
    const oldest = page.entries.at(-1);
    if (token === "" || (oldest !== undefined && olderThan(oldest, from))) {
      return { entries, next: undefined, cut: false };
    }
    if (entries.length >= wanted) {
      return { entries, next: token, cut: false };
    }
  }
  return { entries, next: token, cut: true };
}

/** Whether an entry lies before the first day of the range. */
function olderThan(entry: Pick<AuditEntry, "time">, from: string | undefined): boolean {
  return (
    from !== undefined &&
    from !== "" &&
    entry.time !== undefined &&
    timestampDate(entry.time).getTime() < Date.parse(from)
  );
}

/** One CSV cell; a leading formula character is neutralised so a spreadsheet never runs an entry's text. */
function cell(value: string): string {
  const safe = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
  return `"${safe.replaceAll('"', '""')}"`;
}

/** The entries as CSV with a header row. */
export function auditCsv(entries: readonly AuditEntry[]): string {
  const rows = entries.map((e) =>
    [
      e.time === undefined ? "" : timestampDate(e.time).toISOString(),
      e.actor?.display || e.actor?.id || "",
      e.action,
      `${e.targetKind} ${e.targetId}`.trim(),
      e.requestId,
    ]
      .map(cell)
      .join(","),
  );
  return [["time", "actor", "action", "resource", "request"].join(","), ...rows].join("\r\n");
}
