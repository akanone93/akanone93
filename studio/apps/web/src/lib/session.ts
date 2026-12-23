// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Transport } from "@connectrpc/connect";
import {
  CSRF_HEADER,
  createStudioTransport,
  DevPhoneService,
  NotificationService,
  ORGANIZATION_HEADER,
  PreferencesService,
  StudioEventsService,
  withStudioHeaders,
} from "@plux/api";
import { QueryClient } from "@tanstack/react-query";
import { type KeyWanted, type StepUpBroker, withStepUp } from "./step-up-transport.ts";
import { createStoredObjects, type StoredObjects, type StoredObjectsOptions } from "./stored-objects.ts";

/**
 * The browser session: the transport, the query cache, and the CSRF token and active organisation
 * held in memory only (SEC-101, STU-002). One instance is created by the app root; nothing here is global.
 */
export interface Session {
  readonly transport: Transport;
  readonly queryClient: QueryClient;
  /**
   * The stored objects of the page (pictures, fonts), read with the session's headers and kept in memory only. They
   * are dropped on sign-out, when another session's token arrives and when the organisation changes.
   */
  readonly objects: StoredObjects;
  readonly setCsrfToken: (token: string | undefined) => void;
  /** Names the organisation of the page in every request; undefined on a page outside any. */
  readonly setOrganization: (id: string | undefined) => void;
  /** The organisation requests name, if any. */
  readonly organization: () => string | undefined;
  /**
   * The person's home organisation: the last one a page named, kept on the pages outside any (the profile, the
   * installation). The sidebar shows its navigation, and the person's own preferences and inbox are read in it.
   */
  readonly home: () => string | undefined;
  /** Sets the home organisation, after a reload on a page outside any. */
  readonly setHome: (id: string | undefined) => void;
  /**
   * Registers who asks the person for a step-up when a call is refused for want of one (SEC-103): the app root's
   * dialog. Every call then confirms and is sent again instead of failing; undefined unregisters. `keyWanted` is told of
   * a refusal that an account without a security key cannot get past.
   */
  readonly setStepUp: (broker: StepUpBroker | undefined, keyWanted?: KeyWanted) => void;
}

/**
 * The services whose calls are the person's own rather than the page's: preferences, the inbox, the events stream that
 * carries the inbox's notifications and unread count (ADR-0096) and the phones signed in to the Plux Dev app
 * (ADR-0104) are kept per organisation on the server, and a page outside any, such as the profile, still reaches them in
 * the home organisation.
 */
const personal: ReadonlySet<string> = new Set([
  PreferencesService.typeName,
  NotificationService.typeName,
  StudioEventsService.typeName,
  DevPhoneService.typeName,
]);

/** Creates the session; tests pass their own transport and object store, which get the same headers. */
export function createSession(
  baseUrl: string,
  transport?: Transport,
  fetchObject?: StoredObjectsOptions["fetch"],
): Session {
  let csrf: string | undefined;
  let organization: string | undefined;
  let home: string | undefined;
  let stepUp: StepUpBroker | undefined;
  let keyWanted: KeyWanted | undefined;
  const headers = {
    csrfToken: () => csrf,
    organization: (service: string) => organization ?? (personal.has(service) ? home : undefined),
  };
  const base =
    transport === undefined ? createStudioTransport({ baseUrl, ...headers }) : withStudioHeaders(transport, headers);
  const objects = createStoredObjects({
    headers: () => {
      const h = new Headers();
      if (csrf !== undefined && csrf !== "") {
        h.set(CSRF_HEADER, csrf);
      }
      if (organization !== undefined) {
        h.set(ORGANIZATION_HEADER, organization);
      }
      return h;
    },
    ...(fetchObject !== undefined && { fetch: fetchObject }),
  });
  return {
    transport: withStepUp(
      base,
      () => stepUp,
      () => keyWanted,
    ),
    objects,
    queryClient: new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 30_000 } } }),
    setCsrfToken: (token) => {
      // A session keeps its token for life: another one, or none, is another person or nobody.
      if (csrf !== undefined && token !== csrf) {
        objects.clear();
      }
      csrf = token;
    },
    setOrganization: (id) => {
      if (id !== organization) {
        objects.clear();
      }
      organization = id;
      if (id !== undefined) {
        home = id;
      }
    },
    organization: () => organization,
    home: () => home,
    setHome: (id) => {
      home = id;
    },
    setStepUp: (broker, wanted) => {
      stepUp = broker;
      keyWanted = wanted;
    },
  };
}

const uuidLength = 36;

/** `:org` is the immutable organisation ID optionally followed by a readable slug, which is ignored (R1). */
export function organizationIdOf(param: string): string {
  return param.length > uuidLength && param[uuidLength] === "-" ? param.slice(0, uuidLength) : param;
}
