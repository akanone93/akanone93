// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { createRouterTransport } from "@connectrpc/connect";
import {
  type DocumentChanged,
  DocumentChangedSchema,
  InboxChangedSchema,
  StudioEventsService,
  StudioEventsServiceWatchResponseSchema,
} from "@plux/api";
import { type StreamState, watchStudioEvents } from "./studio-events.ts";

describe("the Studio events stream", () => {
  test("hands inbox counts and document saves to their handlers, then ends with the stream", async () => {
    const transport = createRouterTransport(({ service }) => {
      service(StudioEventsService, {
        async *watch() {
          yield create(StudioEventsServiceWatchResponseSchema, {
            cursor: "1",
            event: { case: "inbox", value: create(InboxChangedSchema, { unread: 3n }) },
          });
          yield create(StudioEventsServiceWatchResponseSchema, {
            cursor: "2",
            event: {
              case: "document",
              value: create(DocumentChangedSchema, { appId: "a1", pluginId: "p1", path: "x.page.json", revision: 4n }),
            },
          });
        },
      });
    });
    const unread: bigint[] = [];
    const documents: DocumentChanged[] = [];
    const states: StreamState[] = [];
    await watchStudioEvents({
      transport,
      signal: new AbortController().signal,
      onState: (s) => states.push(s),
      onInbox: (n) => unread.push(n),
      onReset: () => undefined,
      onDocument: (e) => documents.push(e),
      sleep: async () => undefined,
    });
    expect(unread).toEqual([3n]);
    expect(documents.map((d) => [d.path, d.revision])).toEqual([["x.page.json", 4n]]);
    expect(states.at(-1)).toBe("ended");
  });
});
