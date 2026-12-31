// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create } from "@bufbuild/protobuf";
import { timestampDate } from "@bufbuild/protobuf/wkt";
import { Code, ConnectError, type createRouterTransport, type Interceptor } from "@connectrpc/connect";
import {
  GatewayProfileSchema,
  MessagingService,
  ServerRuntimeSchema,
  ServerRuntimeService,
  ServerRuntimeStatus,
  type ShortCode,
  ShortCodeProof,
  ShortCodeRoutesSchema,
  ShortCodeSchema,
  ShortCodeState,
  SimulatedScreenKind,
  SimulatedScreenSchema,
  UssdAdapterSchema,
  UssdAdapterService,
  UssdDelegateSchema,
  UssdExceptionSchema,
  UssdIdentityService,
  UssdPushService,
  UssdService,
  UssdSimulatorService,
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
  connections?: { id: string; name: string; secretsSet?: string[]; outside?: boolean; problem?: string }[];
  /** UpdateUssdAdapter waits for this approval request. */
  pendingApproval?: string;
  runtimes?: { id: string; name: string }[];
  exceptions?: { id: string; state: string; factors: string[]; approval?: string }[];
  /** The delegates that are configured, by purpose. */
  delegates?: { purpose: string; outside?: boolean; keys?: string[] }[];
  /** The metered usage of one day, and the events of test sessions, oldest first. */
  usage?: { day: string; sessions: number }[];
  events?: string[];
  testNumbers?: { id: string; label: string }[];
  /** SetUssdPushSettings waits for this approval request. */
  pushApproval?: string;
  /** The SMS settings of the app; none are stored when absent. */
  sms?: { adapterId?: string; sender?: string; fromDevices?: boolean; disabledTemplates?: string[] };
  /** Methods, by their local name, that answer with this code for the next `times` calls. */
  fail?: Record<string, { code: Code; times: number }>;
  /** The screens a simulated session shows, one after the other. */
  screens?: { text: string; end?: boolean; leftOut?: { nodeId: string; element: string; reason: string }[] }[];
  /** Every change the screens sent, in order. */
  sent?: unknown[];
}

type Register = Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"];

/** Fails the calls that the fixture says to fail, whichever service they belong to. */
export function ussdFailures(fx: UssdFixture): Interceptor {
  return (next) => (req) => {
    const failure = fx.fail?.[req.method.localName];
    if (failure !== undefined && failure.times > 0) {
      failure.times -= 1;
      throw new ConnectError("the fake server refuses", failure.code);
    }
    return next(req);
  };
}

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
    getUssdSettings: (req) => ({ settings: { appId: req.appId, environment: req.environment, version: 1n } }),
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
    getUssdUsage: () => ({
      usage: (fx.usage ?? []).map((u) => ({
        environment: "production",
        channel: "ussd",
        day: u.day,
        sessions: BigInt(u.sessions),
      })),
    }),
    listUssdTestNumbers: () => ({ testNumbers: fx.testNumbers ?? [] }),
    allowUssdTestNumber: (req) => {
      fx.sent?.push({ allow: req.number, label: req.label, ttl: Number(req.ttlSeconds) });
      return {};
    },
    removeUssdTestNumber: (req) => {
      fx.sent?.push({ remove: req.id });
      return {};
    },
    readUssdDebugEvents: (req) => ({
      events: (fx.events ?? [])
        .map((message, i) => ({ sequence: BigInt(i + 1), payload: { case: "log" as const, value: { message } } }))
        .filter((e) => e.sequence > req.after),
    }),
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
      return { routes: create(ShortCodeRoutesSchema, { version: req.expectedVersion + 1n }) };
    },
  });
  const adapters = (fx.connections ?? []).map((c) =>
    create(UssdAdapterSchema, {
      id: c.id,
      name: c.name,
      profile: "http",
      secretsSet: c.secretsSet ?? [],
      enabled: true,
      ready: c.problem === undefined,
      problem: c.problem ?? "",
      outsideResidencyRegion: c.outside ?? false,
      version: 1n,
    }),
  );
  service(UssdPushService, {
    getUssdPushSettings: () => ({
      settings: {
        registeredName: "Shop",
        quietHours: { start: "21:00", end: "07:00", timeZone: "Africa/Addis_Ababa" },
        version: 2n,
      },
    }),
    setUssdPushSettings: (req) => {
      const s = req.settings;
      fx.sent?.push({
        version: Number(req.expectedVersion),
        uses: [s?.confirmation, s?.serverPrompt, s?.pinInPush],
        name: s?.registeredName,
        start: s?.quietHours?.start,
      });
      return { pendingApproval: fx.pushApproval ?? "" };
    },
  });
  service(MessagingService, {
    getSmsSettings: (req) => ({
      settings: { appId: req.appId, environmentId: req.environmentId, version: fx.sms ? 3n : 0n, ...fx.sms },
    }),
    updateSmsSettings: (req) => {
      const s = req.settings;
      fx.sent?.push({
        sms: s?.adapterId,
        sender: s?.sender,
        phones: s?.fromDevices,
        off: s?.disabledTemplates,
        version: Number(s?.version),
      });
      return {};
    },
  });
  service(UssdAdapterService, {
    listUssdAdapters: () => ({ adapters }),
    listGatewayProfiles: () => ({
      profiles: [
        create(GatewayProfileSchema, {
          id: "http",
          title: "HTTP gateway",
          fields: [
            { name: "url", label: "Endpoint", type: "string", required: true },
            { name: "password", label: "Password", type: "secret", required: true },
          ],
        }),
      ],
    }),
    createUssdAdapter: (req) => {
      fx.sent?.push({ create: req.name, values: { ...req.values }, secrets: { ...req.secrets } });
      return { callbackPath: "/ussd/in/abc123" };
    },
    updateUssdAdapter: (req) => {
      fx.sent?.push({ update: req.name, secrets: { ...req.secrets }, version: Number(req.expectedVersion) });
      return { pendingApproval: fx.pendingApproval ?? "" };
    },
    deleteUssdAdapter: (req) => {
      fx.sent?.push({ delete: req.id });
      return {};
    },
  });
  const exceptions = (fx.exceptions ?? []).map((e) =>
    create(UssdExceptionSchema, {
      id: e.id,
      state: e.state,
      factors: e.factors,
      approvalRequestId: e.approval ?? "",
    }),
  );
  service(UssdIdentityService, {
    getUssdDelegate: (req) => {
      const d = (fx.delegates ?? []).find((x) => x.purpose === req.purpose);
      if (d === undefined) {
        throw new ConnectError("PLX-1004: no delegate", Code.NotFound);
      }
      return {
        delegate: create(UssdDelegateSchema, {
          purpose: d.purpose,
          transport: "https",
          endpoint: "https://bank.example/auth",
          clientCertificate: "CERT",
          clientKeySet: true,
          outsideResidencyRegion: d.outside ?? false,
          version: 4n,
          keys: (d.keys ?? []).map((keyId) => ({ id: keyId, keyId, use: "pin" })),
        }),
      };
    },
    putUssdDelegate: (req) => {
      fx.sent?.push({
        put: req.purpose,
        endpoint: req.endpoint,
        key: req.clientKey,
        enabled: req.enabled,
        version: Number(req.expectedVersion),
        ...(req.allowPrivateAddresses ? { private: true } : {}),
      });
      return {};
    },
    addInstitutionKey: (req) => {
      fx.sent?.push({ key: req.keyId, use: req.use, bytes: [...req.publicKey] });
      return {};
    },
    deleteUssdDelegate: (req) => {
      fx.sent?.push({ delete: req.purpose, version: Number(req.expectedVersion) });
      return {};
    },
    retireInstitutionKey: (req) => {
      fx.sent?.push({ retire: req.institutionKeyId });
      return {};
    },
    testUssdDelegate: (req) => {
      fx.sent?.push({ test: req.msisdn });
      return {
        ok: false,
        steps: [
          { name: "connect", ok: true },
          { name: "reply", ok: false, problem: "bad reply" },
        ],
      };
    },
    listUssdExceptions: () => ({ exceptions }),
    requestUssdException: (req) => {
      fx.sent?.push({
        request: req.appId,
        environment: req.environment,
        factors: req.factors,
        guards: req.guards,
        unknown: req.acceptUnknownSimSwap,
        reason: req.reason,
        ends: req.expiresAt === undefined ? "" : timestampDate(req.expiresAt).toISOString(),
      });
      return { exception: create(UssdExceptionSchema, { approvalRequestId: "apr1" }) };
    },
    revokeUssdException: (req) => {
      fx.sent?.push({ revoke: req.exceptionId, reason: req.reason });
      return {};
    },
  });
  const screens = (fx.screens ?? []).map((x) =>
    create(SimulatedScreenSchema, {
      text: x.text,
      kind: x.end ? SimulatedScreenKind.END : SimulatedScreenKind.CHOICE,
      encoding: "gsm7",
      characters: x.text.length,
      charactersAllowed: 182,
      leftOut: x.leftOut ?? [],
    }),
  );
  let shown = 0;
  const next = () => {
    const screen = screens[shown];
    shown += 1;
    return screen === undefined ? {} : { screen };
  };
  service(UssdSimulatorService, {
    simulateStart: (req) => {
      fx.sent?.push({ simulate: req.dial, app: req.appId, environment: req.environmentId, profile: req.profile });
      shown = 0;
      return { sessionId: "sim-1", ...next() };
    },
    simulateStep: next,
    simulateEnd: () => ({}),
  });
  const runtimes = (fx.runtimes ?? []).map((r) =>
    create(ServerRuntimeSchema, { id: r.id, name: r.name, status: ServerRuntimeStatus.ACTIVE }),
  );
  service(ServerRuntimeService, {
    listServerRuntimes: () => ({ serverRuntimes: runtimes }),
    enrolServerRuntime: (req) => {
      fx.sent?.push({ enrol: req.name, request: req.request, apps: req.scopes.map((s) => s.appId) });
      return {};
    },
    revokeServerRuntime: (req) => {
      fx.sent?.push({ revoke: req.serverRuntimeId, reason: req.reason });
      return {};
    },
  });
}
