// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { limitDefault } from "@plux/schema";
import { Button, Icon } from "@plux/ui";
import type { ReactElement } from "react";
import { FieldGrid } from "../../components/editor-sheet.tsx";
import { useProblem, useSource } from "./source-context.tsx";
import { ChoiceField, FlagField, NONE, NumberField, Problem, TextField } from "./source-fields.tsx";
import { CACHE_POLICIES, MOCK_ERRORS, PAGE_STYLES, withCache, withPagination } from "./source-loading-model.ts";
import { getAt, type Path } from "./source-model.ts";
import { SourceFold } from "./source-section.tsx";
import { emptyOf } from "./source-types.ts";
import { ValueField } from "./source-value.tsx";
import { isObject } from "./use-document.ts";

const CACHE: Path = ["config", "cache"];
const PAGES: Path = ["config", "pagination"];
const EMPTY: Path = ["config", "mocks", "empty"];
const ERROR: Path = ["config", "mocks", "error"];

/** How long an answer is kept on the device, and when it is used (DAT-010). */
export function CacheSection(): ReactElement {
  const { source, set, m } = useSource();
  const cache = getAt(source, CACHE);
  const on = isObject(cache);
  const labels = {
    networkOnly: m.cacheNetworkOnly,
    cacheFirst: m.cacheFirst,
    networkFirst: m.cacheNetworkFirst,
    staleWhileRevalidate: m.cacheStale,
  };
  return (
    <SourceFold id="cache" icon="clock" title={m.cache} under={[CACHE]} set={on ? 1 : 0}>
      <ChoiceField
        path={[...CACHE, "policy"]}
        label={m.cachePolicy}
        help={m.cacheHelp}
        fallback={NONE}
        options={[{ value: NONE, label: m.cacheNone }, ...CACHE_POLICIES.map((p) => ({ value: p, label: labels[p] }))]}
        onChoose={(v) => set(CACHE, v === NONE ? undefined : withCache(cache, v))}
      />
      {on && cache["policy"] !== "networkOnly" && (
        <>
          <FieldGrid>
            <NumberField path={[...CACHE, "ttlSeconds"]} label={m.cacheTtl} min={1} />
            <TextField path={[...CACHE, "key"]} label={m.cacheKey} help={m.cacheKeyHelp} />
          </FieldGrid>
          <FlagField path={[...CACHE, "encrypted"]} label={m.cacheEncrypted} help={m.cacheEncryptedHelp} />
        </>
      )}
      <Problem text={useProblem(CACHE)} />
    </SourceFold>
  );
}

/** How the next part of a long list is asked for (DAT-011). */
export function PaginationSection(): ReactElement {
  const { source, set, m } = useSource();
  const pages = getAt(source, PAGES);
  const on = isObject(pages);
  const style = on ? pages["style"] : undefined;
  const labels = { cursor: m.pagesCursor, page: m.pagesPage, offset: m.pagesOffset };
  const max = String(limitDefault("data.pageSize"));
  return (
    <SourceFold id="pagination" icon="list-checks" title={m.pages} under={[PAGES]} set={on ? 1 : 0}>
      <ChoiceField
        path={[...PAGES, "style"]}
        label={m.pagesStyle}
        help={m.pagesHelp}
        fallback={NONE}
        options={[{ value: NONE, label: m.pagesNone }, ...PAGE_STYLES.map((s) => ({ value: s, label: labels[s] }))]}
        onChoose={(v) => set(PAGES, v === NONE ? undefined : withPagination(pages, v))}
      />
      {on && (
        <FieldGrid>
          <NumberField path={[...PAGES, "pageSize"]} label={m.pageSize} help={m.pageSizeHelp(max)} min={1} />
          <TextField path={[...PAGES, "sizeParam"]} label={m.sizeParam} />
          {style === "cursor" && (
            <>
              <TextField path={[...PAGES, "cursorParam"]} label={m.cursorParam} />
              <TextField path={[...PAGES, "nextCursor"]} label={m.nextCursor} help={m.nextCursorHelp} />
            </>
          )}
          {style === "page" && (
            <>
              <TextField path={[...PAGES, "pageParam"]} label={m.pageParam} />
              <NumberField path={[...PAGES, "firstPage"]} label={m.firstPage} />
            </>
          )}
          {style === "offset" && <TextField path={[...PAGES, "offsetParam"]} label={m.offsetParam} />}
          <TextField path={[...PAGES, "hasMore"]} label={m.hasMore} help={m.hasMoreHelp} />
        </FieldGrid>
      )}
      <Problem text={useProblem(PAGES)} />
    </SourceFold>
  );
}

/** What the canvas shows for the source's empty and error states (DAT-080); the mock itself is the loaded one. */
export function MocksSection(): ReactElement {
  const { source, set, canEdit, types, m } = useSource();
  const type = String(source["type"] ?? "");
  const empty = getAt(source, EMPTY);
  const error = getAt(source, ERROR);
  const labels = {
    network: m.errorNetwork,
    http: m.errorHttp,
    timeout: m.errorTimeout,
    validation: m.errorValidation,
    function: m.errorFunction,
    permission: m.errorPermission,
    cancelled: m.errorCancelled,
    custom: m.errorCustom,
  };
  const kept = isObject(error) ? error : {};
  return (
    <SourceFold
      id="mocks"
      icon="eye"
      title={m.mocks}
      under={[["config", "mocks"]]}
      set={(empty === undefined ? 0 : 1) + (error === undefined ? 0 : 1)}
    >
      <p className="text-caption text-muted-foreground">{m.mocksHelp}</p>
      {empty !== undefined && <ValueField path={EMPTY} type={type} label={m.mockEmpty} />}
      <div>
        <Button
          size="sm"
          variant="secondary"
          disabled={!canEdit}
          onClick={() => set(EMPTY, empty === undefined ? emptyOf(type, types) : undefined)}
        >
          <Icon name={empty === undefined ? "plus" : "trash"} />
          {empty === undefined ? m.mockEmptyAdd : m.mockEmptyRemove}
        </Button>
      </div>
      <FieldGrid>
        <ChoiceField
          path={[...ERROR, "kind"]}
          label={m.mockError}
          fallback={NONE}
          options={[
            { value: NONE, label: m.mockErrorNone },
            ...MOCK_ERRORS.map((k) => ({ value: k, label: labels[k] })),
          ]}
          onChoose={(v) => set(ERROR, v === NONE ? undefined : { ...kept, kind: v })}
        />
        {error !== undefined && (
          <>
            <NumberField path={[...ERROR, "status"]} label={m.mockStatus} />
            <TextField path={[...ERROR, "message"]} label={m.mockMessage} />
          </>
        )}
      </FieldGrid>
    </SourceFold>
  );
}
