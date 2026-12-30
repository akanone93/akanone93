// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import {
  type DescMethodServerStreaming,
  type DescMethodUnary,
  fromBinary,
  type MessageShape,
  toBinary,
} from "@bufbuild/protobuf";
import type { Page } from "@playwright/test";
import {
  AiProviderService,
  AiService,
  AnalyticsService,
  AppProjectService,
  ApprovalService,
  AppService,
  AssetService,
  AuditService,
  BreakGlassService,
  ComplianceService,
  ComponentService,
  ControlService,
  DeviceService,
  DevSessionService,
  DocumentService,
  ExperimentService,
  FederationService,
  FlagService,
  FunctionAdminService,
  GovernanceService,
  IdentityService,
  InstallationService,
  LanguageServerService,
  LicenseService,
  ManifestService,
  NotificationService,
  OrgService,
  PluginService,
  PreferencesService,
  PublishService,
  ReleaseRequestService,
  ReleaseService,
  ReplayService,
  RolloutService,
  SecurityAdminService,
  ServerRuntimeService,
  TemplateService,
  TestRunService,
  UssdAdapterService,
  UssdIdentityService,
  UssdPushService,
  UssdService,
  UssdSimulatorService,
} from "@plux/api";
import { createUpstream, type UpstreamData } from "../apps/web/src/test-upstream.ts";

const services = [
  AiProviderService,
  AiService,
  AnalyticsService,
  ApprovalService,
  AppProjectService,
  AppService,
  AssetService,
  AuditService,
  BreakGlassService,
  ComplianceService,
  ComponentService,
  ControlService,
  DeviceService,
  DevSessionService,
  DocumentService,
  ExperimentService,
  FederationService,
  FlagService,
  FunctionAdminService,
  GovernanceService,
  IdentityService,
  InstallationService,
  LanguageServerService,
  LicenseService,
  ManifestService,
  NotificationService,
  OrgService,
  PluginService,
  PreferencesService,
  PublishService,
  ReleaseRequestService,
  ReleaseService,
  ReplayService,
  RolloutService,
  SecurityAdminService,
  ServerRuntimeService,
  TemplateService,
  TestRunService,
  // The text channel services, faked by test-ussd.ts inside createUpstream.
  UssdAdapterService,
  UssdIdentityService,
  UssdPushService,
  UssdService,
  UssdSimulatorService,
];

/** One message of a Connect stream as it goes over the wire: a flag, the length, the bytes. */
function envelope(flag: number, body: Uint8Array): Buffer {
  const head = Buffer.alloc(5);
  head.writeUInt8(flag, 0);
  head.writeUInt32BE(body.length, 1);
  return Buffer.concat([head, body]);
}

const END_OF_STREAM = 2;

/** The answer of a server stream, whole: a route cannot send its body in parts, so the messages arrive together. */
async function streamed(
  transport: ReturnType<typeof createUpstream>,
  desc: DescMethodServerStreaming,
  headers: Headers,
  body: Buffer | null,
): Promise<Buffer> {
  // The request is one envelope; its flag and length come first.
  const input = fromBinary(desc.input, new Uint8Array(body ?? []).subarray(5));
  async function* one() {
    yield input;
  }
  const res = await transport.stream(desc, undefined, undefined, headers, one() as never);
  const parts: Buffer[] = [];
  for await (const message of res.message) {
    parts.push(envelope(0, toBinary(desc.output, message as MessageShape<typeof desc.output>)));
  }
  return Buffer.concat([...parts, envelope(END_OF_STREAM, new TextEncoder().encode("{}"))]);
}

/**
 * The BFF's /api/* answered by the in-memory upstream the unit tests use: real Connect messages, no live server.
 * Every service the upstream implements is routed; a method it lacks answers `unimplemented`.
 */
export async function mockUpstream(p: Page, data: UpstreamData): Promise<void> {
  const transport = createUpstream(data);
  await p.route("**/api/plux.v1.*/*", async (route) => {
    const [, , typeName, name] = new URL(route.request().url()).pathname.split("/");
    const desc = services.find((s) => s.typeName === typeName)?.methods.find((m) => m.name === name);
    if (desc?.parent === AiService && desc.methodKind === "server_streaming") {
      const headers = new Headers(route.request().headers());
      return route.fulfill({
        status: 200,
        contentType: "application/connect+proto",
        body: await streamed(transport, desc as DescMethodServerStreaming, headers, route.request().postDataBuffer()),
      });
    }
    if (desc === undefined || desc.methodKind !== "unary") {
      return route.fulfill({
        status: 404,
        contentType: "application/json",
        body: JSON.stringify({ code: "unimplemented", message: "unmocked" }),
      });
    }
    try {
      const input = fromBinary(desc.input, route.request().postDataBuffer() ?? new Uint8Array());
      const res = await transport.unary(
        desc as DescMethodUnary,
        undefined,
        undefined,
        new Headers(route.request().headers()),
        input as never,
      );
      return route.fulfill({
        status: 200,
        contentType: "application/proto",
        body: Buffer.from(toBinary(desc.output, res.message as never)),
      });
    } catch (e) {
      const err = e as { code: number; rawMessage: string };
      return route.fulfill({
        status: 400,
        contentType: "application/json",
        body: JSON.stringify({ code: String(err.code), message: err.rawMessage }),
      });
    }
  });
}
