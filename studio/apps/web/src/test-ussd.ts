// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create } from "@bufbuild/protobuf";
import { Code, ConnectError, type createRouterTransport } from "@connectrpc/connect";
import {
  type ShortCode,
  ShortCodeProof,
  ShortCodeRoutesSchema,
  ShortCodeSchema,
  ShortCodeState,
  UssdAdapterService,
  UssdService,
} from "@plux/api";

/** A short code of the organisation, as the text channel pages read it. */
export interface UssdCode {
  id: string;
  code: string;
  orgId?: string;
  state?: ShortCodeState;
}

export interface UssdFixture {
  codes?: UssdCode[];
  /** The routes of the code the routes page opens, at this version. */
  routes?: { version: number; menu: { appId: string; environment: string; label?: string }[] };
  /** SetShortCodeRoutes is refused with this text, as the server words it. */
  refuseRoutes?: string;
  /** Every change the screens sent, in order. */
  sent?: unknown[];
}

type Register = Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"];

/** The text channel services in memory. */
export function ussdServices(service: Register, fx: UssdFixture): void {
  const codes: ShortCode[] = (fx.codes ?? []).map((c) =>
    create(ShortCodeSchema, {
      id: c.id,
      code: c.code,
      orgId: c.orgId ?? "",
      country: "ET",
      state: c.state ?? ShortCodeState.UNPROVEN,
      proof: c.state === ShortCodeState.PROVEN ? ShortCodeProof.DIAL : ShortCodeProof.UNSPECIFIED,
    }),
  );
  const find = (id: string) => {
    const code = codes.find((c) => c.id === id);
    if (code === undefined) {
      throw new ConnectError("PLX-1004: no such short code", Code.NotFound);
    }
    return code;
  };
  service(UssdService, {
    listShortCodes: (req) => ({
      shortCodes: req.orgId === "" ? codes.filter((c) => c.state === ShortCodeState.PROVEN) : codes,
    }),
    registerShortCode: (req) => {
      fx.sent?.push({ register: req.code, country: req.country });
      const code = create(ShortCodeSchema, {
        id: `sc${codes.length + 1}`,
        code: req.code,
        country: req.country,
        state: ShortCodeState.UNPROVEN,
      });
      codes.push(code);
      return { shortCode: code };
    },
    startShortCodeProof: (req) => {
      fx.sent?.push({ prove: req.shortCodeId });
      return { dial: "*804*4471#" };
    },
    decideShortCode: (req) => {
      fx.sent?.push({ decide: req.shortCodeId, approve: req.approve, note: req.note });
      const code = find(req.shortCodeId);
      code.state = req.approve ? ShortCodeState.ACTIVE : ShortCodeState.REFUSED;
      return { shortCode: code };
    },
    releaseShortCode: (req) => {
      fx.sent?.push({ release: req.shortCodeId });
      codes.splice(codes.indexOf(find(req.shortCodeId)), 1);
      return {};
    },
    getShortCodeRoutes: (req) => ({
      routes: create(ShortCodeRoutesSchema, {
        shortCodeId: req.shortCodeId,
        version: BigInt(fx.routes?.version ?? 0),
        menu: (fx.routes?.menu ?? []).map((m) => ({
          app: { appId: m.appId, environment: m.environment },
          label: m.label === undefined ? {} : { en: m.label },
        })),
      }),
    }),
    setShortCodeRoutes: (req) => {
      fx.sent?.push({
        version: Number(req.expectedVersion),
        menu: req.routes?.menu.map((m) => m.app?.appId ?? ""),
      });
      if (fx.refuseRoutes !== undefined) {
        throw new ConnectError(fx.refuseRoutes, Code.FailedPrecondition);
      }
      return { routes: { ...req.routes, version: req.expectedVersion + 1n } };
    },
  });
  service(UssdAdapterService, { listUssdAdapters: () => ({ adapters: [] }) });
}
