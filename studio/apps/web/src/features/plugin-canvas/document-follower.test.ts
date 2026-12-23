// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { type Document, DocumentChangedSchema, DocumentSchema } from "@plux/api";
import { QueryClient } from "@tanstack/react-query";
import { createDocumentFollower } from "./document-follower.ts";
import { pluginDocumentsKey, projectDocumentsKey, withParsedDocument } from "./use-plugin-documents.ts";

const doc = (pluginId: string, path: string, revision: bigint, title: string): Document =>
  create(DocumentSchema, {
    appId: "a1",
    pluginId,
    path,
    revision,
    content: new TextEncoder().encode(JSON.stringify({ title })),
  });
const changed = (pluginId: string, path: string, revision: bigint) =>
  create(DocumentChangedSchema, { appId: "a1", pluginId, path, revision });

const HOME = "plugins/shop/pages/home.page.json";
const OFFERS = "plugins/cards/pages/offers.page.json";

/** A follower on a fresh cache, with a clock the test advances and a server that counts reads. */
function setup(serve: (path: string) => Document | undefined) {
  const queryClient = new QueryClient();
  const timers: (() => void)[] = [];
  const reads: string[] = [];
  const follower = createDocumentFollower({
    queryClient,
    fetchDocument: async (_app, _plugin, path) => {
      reads.push(path);
      return serve(path);
    },
    schedule: (fn) => {
      timers.push(fn);
      return () => {
        const at = timers.indexOf(fn);
        if (at !== -1) {
          timers.splice(at, 1);
        }
      };
    },
  });
  const elapse = async () => {
    for (const fn of timers.splice(0)) {
      fn();
    }
    await new Promise((r) => setTimeout(r, 0));
  };
  const titleIn = (key: readonly unknown[], path: string) =>
    (
      queryClient.getQueryData<{ path: string; parsed: unknown }[]>(key)?.find((d) => d.path === path)?.parsed as
        | { title?: string }
        | undefined
    )?.title;
  return { queryClient, follower, reads, timers, elapse, titleIn };
}

describe("following other people's saves (systematic audit AUD-API-09)", () => {
  test("a teammate's burst of saves to another plugin reaches the project's documents with one read", async () => {
    const t = setup(() => doc("p2", OFFERS, 8n, "Offers, edited"));
    t.queryClient.setQueryData(projectDocumentsKey("a1"), [withParsedDocument(doc("p2", OFFERS, 3n, "Offers"))]);
    for (const r of [4n, 5n, 6n, 7n, 8n]) {
      t.follower.onDocument(changed("p2", OFFERS, r));
    }
    expect(t.reads).toEqual([]);
    await t.elapse();
    expect(t.reads).toEqual([OFFERS]);
    expect(t.titleIn(projectDocumentsKey("a1"), OFFERS)).toBe("Offers, edited");
  });

  test("this tab's own save, already in its plugin's list, is copied to the project's list without a read", async () => {
    const t = setup(() => undefined);
    t.queryClient.setQueryData(pluginDocumentsKey("a1", "p1"), [withParsedDocument(doc("p1", HOME, 5n, "Home, mine"))]);
    t.queryClient.setQueryData(projectDocumentsKey("a1"), [withParsedDocument(doc("p1", HOME, 4n, "Home"))]);
    t.follower.onDocument(changed("p1", HOME, 5n));
    await t.elapse();
    expect(t.reads).toEqual([]);
    expect(t.titleIn(projectDocumentsKey("a1"), HOME)).toBe("Home, mine");
  });

  test("nothing is read or scheduled while no list holding the document is cached", async () => {
    const t = setup(() => doc("p2", OFFERS, 2n, "Offers"));
    t.follower.onDocument(changed("p2", OFFERS, 2n));
    expect(t.timers.length).toBe(0);
    await t.elapse();
    expect(t.reads).toEqual([]);
  });

  test("a new document is added and a deleted one removed", async () => {
    const t = setup((path) => (path === OFFERS ? doc("p2", OFFERS, 1n, "New offers") : undefined));
    t.queryClient.setQueryData(projectDocumentsKey("a1"), [withParsedDocument(doc("p1", HOME, 4n, "Home"))]);
    t.follower.onDocument(changed("p2", OFFERS, 1n));
    t.follower.onDocument(changed("p1", HOME, 5n));
    await t.elapse();
    expect(t.titleIn(projectDocumentsKey("a1"), OFFERS)).toBe("New offers");
    expect(t.titleIn(projectDocumentsKey("a1"), HOME)).toBeUndefined();
  });

  test("a disposed follower reads nothing more", async () => {
    const t = setup(() => doc("p2", OFFERS, 9n, "Offers"));
    t.queryClient.setQueryData(projectDocumentsKey("a1"), [withParsedDocument(doc("p2", OFFERS, 3n, "Offers"))]);
    t.follower.onDocument(changed("p2", OFFERS, 9n));
    t.follower.dispose();
    await t.elapse();
    expect(t.reads).toEqual([]);
  });
});
