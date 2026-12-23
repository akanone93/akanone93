// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the cache, the pages and the mocks of a data source (DAT-010, DAT-011, DAT-080). */
export function loadingMessages(i18n: I18n) {
  return {
    cache: i18n._({
      id: "designers.source.cache",
      message: "Cache",
      comment: "Heading of the settings that keep an API's answer on the device.",
    }),
    cachePolicy: i18n._({
      id: "designers.source.cachePolicy",
      message: "Keep answers on the device",
      comment: "Label of the choice of a caching policy.",
    }),
    cacheHelp: i18n._({
      id: "designers.source.cacheHelp",
      message: "Refreshing the data always asks the API.",
      comment: "Help under the choice of a caching policy.",
    }),
    cacheNone: i18n._({
      id: "designers.source.cacheNone",
      message: "No",
      comment: "Choice: answers are not kept.",
    }),
    cacheFirst: i18n._({
      id: "designers.source.cacheFirst",
      message: "Use the kept answer until it expires",
      comment: "Choice of a caching policy (cacheFirst).",
    }),
    cacheNetworkFirst: i18n._({
      id: "designers.source.cacheNetworkFirst",
      message: "Ask the API, use the kept answer when it cannot be reached",
      comment: "Choice of a caching policy (networkFirst).",
    }),
    cacheStale: i18n._({
      id: "designers.source.cacheStale",
      message: "Show the kept answer, then refresh it",
      comment: "Choice of a caching policy (staleWhileRevalidate).",
    }),
    cacheNetworkOnly: i18n._({
      id: "designers.source.cacheNetworkOnly",
      message: "Never, always ask the API",
      comment: "Choice of a caching policy (networkOnly).",
    }),
    cacheTtl: i18n._({
      id: "designers.source.cacheTtl",
      message: "Expires after (seconds)",
      comment: "Label of the time a kept answer is used.",
    }),
    cacheKey: i18n._({
      id: "designers.source.cacheKey",
      message: "Cache key",
      comment: "Label of the name an answer is kept under.",
    }),
    cacheKeyHelp: i18n._({
      id: "designers.source.cacheKeyHelp",
      message: "Sources with the same key share an answer. Empty keeps one per request.",
      comment: "Help under the cache key.",
    }),
    cacheEncrypted: i18n._({
      id: "designers.source.cacheEncrypted",
      message: "Encrypt the kept answer",
      comment: "Label of the switch that encrypts kept answers.",
    }),
    cacheEncryptedHelp: i18n._({
      id: "designers.source.cacheEncryptedHelp",
      message: "Always on for a source that sends the user's sign-in.",
      comment: "Help beside the switch that encrypts kept answers.",
    }),
    pages: i18n._({
      id: "designers.source.pages",
      message: "Pages",
      comment: "Heading of the settings that load a long list in parts.",
    }),
    pagesStyle: i18n._({
      id: "designers.source.pagesStyle",
      message: "Load a long list in parts",
      comment: "Label of the choice of a pagination style.",
    }),
    pagesHelp: i18n._({
      id: "designers.source.pagesHelp",
      message: "The source's value has to be a list. A list on a page asks for the next part when its end is reached.",
      comment: "Help under the choice of a pagination style.",
    }),
    pagesNone: i18n._({
      id: "designers.source.pagesNone",
      message: "No, the API answers with everything",
      comment: "Choice: no pagination.",
    }),
    pagesCursor: i18n._({
      id: "designers.source.pagesCursor",
      message: "With the marker the last answer gave",
      comment: "Choice of a pagination style (cursor).",
    }),
    pagesPage: i18n._({
      id: "designers.source.pagesPage",
      message: "By page number",
      comment: "Choice of a pagination style (page).",
    }),
    pagesOffset: i18n._({
      id: "designers.source.pagesOffset",
      message: "By the number of entries to skip",
      comment: "Choice of a pagination style (offset).",
    }),
    pageSize: i18n._({
      id: "designers.source.pageSize",
      message: "Entries in a part",
      comment: "Label of the number of entries of a page.",
    }),
    pageSizeHelp: (max: string) =>
      i18n._({
        id: "designers.source.pageSizeHelp",
        message: "From 1 to {max}.",
        values: { max },
        comment: "Help under the number of entries of a page; {max} is the limit.",
      }),
    sizeParam: i18n._({
      id: "designers.source.sizeParam",
      message: "Parameter for the size",
      comment: "Label of the name of the parameter that carries the page size.",
    }),
    cursorParam: i18n._({
      id: "designers.source.cursorParam",
      message: "Parameter for the marker",
      comment: "Label of the name of the parameter that carries the cursor.",
    }),
    nextCursor: i18n._({
      id: "designers.source.nextCursor",
      message: "Marker in the answer",
      comment: "Label of the path to the next cursor in an answer.",
    }),
    nextCursorHelp: i18n._({
      id: "designers.source.nextCursorHelp",
      message: "Names joined by dots, such as meta.next.",
      comment: "Help under the path to the next cursor.",
    }),
    pageParam: i18n._({
      id: "designers.source.pageParam",
      message: "Parameter for the page number",
      comment: "Label of the name of the parameter that carries the page number.",
    }),
    firstPage: i18n._({
      id: "designers.source.firstPage",
      message: "Number of the first page",
      comment: "Label of the number the API gives its first page.",
    }),
    offsetParam: i18n._({
      id: "designers.source.offsetParam",
      message: "Parameter for the entries to skip",
      comment: "Label of the name of the parameter that carries the offset.",
    }),
    hasMore: i18n._({
      id: "designers.source.hasMore",
      message: "Where the answer says there is more",
      comment: "Label of the path to the flag that says whether more pages exist.",
    }),
    hasMoreHelp: i18n._({
      id: "designers.source.hasMoreHelp",
      message: "Empty: there is more while a part is full.",
      comment: "Help under the path to the flag that says whether more pages exist.",
    }),
    mocks: i18n._({
      id: "designers.source.mocks",
      message: "Empty and error states",
      comment: "Heading of the mocks for a source without data and one that fails.",
    }),
    mocksHelp: i18n._({
      id: "designers.source.mocksHelp",
      message: "What the canvas shows when you preview these states. Apps never get them.",
      comment: "Help over the mocks of the empty and error states.",
    }),
    mockEmpty: i18n._({
      id: "designers.source.mockEmpty",
      message: "Value without data",
      comment: "Label of the mock of a source without data.",
    }),
    mockEmptyAdd: i18n._({
      id: "designers.source.mockEmptyAdd",
      message: "Add an empty state",
      comment: "Button that adds the mock of a source without data.",
    }),
    mockEmptyRemove: i18n._({
      id: "designers.source.mockEmptyRemove",
      message: "Remove the empty state",
      comment: "Button that removes the mock of a source without data.",
    }),
    mockError: i18n._({
      id: "designers.source.mockError",
      message: "Error to show",
      comment: "Label of the kind of error the error preview fails with.",
    }),
    mockErrorNone: i18n._({
      id: "designers.source.mockErrorNone",
      message: "The usual one",
      comment: "Choice: the error preview fails with Studio's own error.",
    }),
    mockStatus: i18n._({
      id: "designers.source.mockStatus",
      message: "HTTP status",
      comment: "Label of the HTTP status of the error mock.",
    }),
    mockMessage: i18n._({
      id: "designers.source.mockMessage",
      message: "Error message",
      comment: "Label of the message of the error mock.",
    }),
    errorNetwork: i18n._({
      id: "designers.source.errorNetwork",
      message: "No connection",
      comment: "Kind of error (network).",
    }),
    errorHttp: i18n._({
      id: "designers.source.errorHttp",
      message: "The API refuses",
      comment: "Kind of error (http).",
    }),
    errorTimeout: i18n._({
      id: "designers.source.errorTimeout",
      message: "The API takes too long",
      comment: "Kind of error (timeout).",
    }),
    errorPermission: i18n._({
      id: "designers.source.errorPermission",
      message: "Not allowed",
      comment: "Kind of error (permission).",
    }),
    errorValidation: i18n._({
      id: "designers.source.errorValidation",
      message: "Invalid data",
      comment: "Kind of error (validation).",
    }),
    errorFunction: i18n._({
      id: "designers.source.errorFunction",
      message: "A function fails",
      comment: "Kind of error (function).",
    }),
    errorCancelled: i18n._({
      id: "designers.source.errorCancelled",
      message: "Cancelled",
      comment: "Kind of error (cancelled).",
    }),
    errorCustom: i18n._({
      id: "designers.source.errorCustom",
      message: "Another error",
      comment: "Kind of error (custom).",
    }),
  };
}
