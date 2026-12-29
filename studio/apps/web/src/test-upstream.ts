// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create } from "@bufbuild/protobuf";
import { timestampFromMs } from "@bufbuild/protobuf/wkt";
import { Code, ConnectError, createRouterTransport, type ServiceImpl } from "@connectrpc/connect";
import {
  type AdvanceReleaseRequestRequest,
  AiProviderService,
  AnalyticsService,
  type ApplyChangeSetRequest,
  AppProjectService,
  ApprovalRequestSchema,
  ApprovalService,
  AppService,
  AssetSchema,
  AssetService,
  AuditService,
  BreakGlassService,
  ComplianceService,
  ComponentService,
  ControlSchema,
  ControlService,
  CSRF_HEADER,
  DevDeviceSchema,
  type DevEvent,
  DeviceSchema,
  DeviceService,
  type DevJoinState,
  DevPhoneSchema,
  DevPhoneService,
  DevSessionService,
  type DevSessionServiceSendCommandRequest,
  DocumentSchema,
  DocumentService,
  ExperimentService,
  FederationService,
  FlagService,
  FunctionAdminService,
  type UserIdentityProvider as GatewayProvider,
  type Upstream as GatewayUpstream,
  type ConfigValue as GatewayValue,
  GetCurrentUserResponseSchema,
  type GetReplayRequest,
  GovernanceService,
  IdentityService,
  InboxItemSchema,
  InstallationService,
  KeyStorage,
  KillSwitchScope,
  LanguageServerService,
  LicenseService,
  LockSchema,
  ManifestService,
  MemberSchema,
  NotificationService,
  ORGANIZATION_HEADER,
  OrganizationSchema,
  OrgService,
  PhoneSignInState,
  PluginSchema,
  PluginService,
  PluginVersionSchema,
  PreferencesSchema,
  PreferencesService,
  PublishService,
  ReleaseRequestService,
  ReleaseSchema,
  ReleaseService,
  ReplayService,
  RolloutSchema,
  RolloutService,
  SecurityAdminService,
  TemplateService,
  TestRunService,
  UserSchema,
} from "@plux/api";
import { applyPatch, type JsonPatchOp, type JsonValue } from "./features/editor/json-patch.ts";
import {
  type AdminData,
  analyticsAdmin,
  appAdmin,
  auditAdmin,
  complianceAdmin,
  federationAdmin,
  governanceAdmin,
  identityAdmin,
  installationAdmin,
  licenseAdmin,
  orgAdmin,
  refuse as refuseAdmin,
} from "./test-admin.ts";
import { type AiFixture, aiServices } from "./test-ai.ts";
import { type AiAdminFixture, aiProviderAdmin } from "./test-ai-admin.ts";
import { type AppsGridFixture, createAppsGrid } from "./test-apps.ts";
import { type ProjectsData, projectsHandlers } from "./test-projects.ts";
import { type UssdFixture, ussdFailures, ussdServices } from "./test-ussd.ts";

export const orgA = "0192f000-0000-7000-8000-00000000000a";
export const orgB = "0192f000-0000-7000-8000-00000000000b";
/** The ID CreateOrganization gives the organisation it creates. */
export const orgNew = "0192f000-0000-7000-8000-0000000000c0";

/** The Devices and security area (STU-115): what the device, security and manifest RPCs return, and what they receive. */
export interface SecurityData {
  devices?: {
    id: string;
    platform: string;
    hostBuild: string;
    assuranceLevel: string;
    revoked?: boolean;
    keyStorage?: KeyStorage;
    installedSequence?: bigint;
  }[];
  profile?: string;
  version?: number;
  settings?: Record<string, unknown>;
  keys?: { keyId: string; role: string; algorithm: string; environmentType: string }[];
  roots?: number;
  revoked?: { deviceId: string; reason: string }[];
  /** The overrides the environment stores, as the object the server returns. */
  overrides?: Record<string, unknown>;
  profiles?: { profile: string; environmentId: string; expectedVersion: bigint; overrides: string }[];
  /** The step-up RPCs the Studio called, in order. */
  stepUps?: string[];
  /** The account has no security key, so no step-up can begin. */
  noKey?: boolean;
  putDocuments?: { path: string; content: string; ifRevision: bigint }[];
  /** Every read fails. */
  failing?: boolean;
  /** The gateway of the environment (build log row 199): what it holds and the changes Studio made, in order. */
  gateway?: {
    upstreams: GatewayUpstream[];
    values: GatewayValue[];
    provider?: GatewayProvider | undefined;
    calls: string[];
    /** Creating an upstream and setting a value are refused with this reason. */
    refuse?: string;
  };
}

/** The Approvals area (STU-102): requests with their evidence, break-glass reviews, policies and the simulator. */
export interface ApprovalsData {
  requests?: {
    id: string;
    appId: string;
    status: string;
    requestedBy: string;
    summary: string;
    subject?: string;
    resource?: string;
    approvalsRequired?: number;
    diff?: string;
    risk?: string;
    /** The evidence's reports by kind, each sent as JSON. */
    reports?: { kind: string; content: unknown }[];
    /** When the request was opened, in milliseconds; the server lists newest first. */
    createdAt?: number;
    decisions?: { id: string; decider: string; decision: string; comment: string; auditSequence?: number }[];
  }[];
  breakGlass?: {
    id: string;
    action: string;
    subject: string;
    invokedBy: string;
    reviewStatus: string;
    overdue?: boolean;
  }[];
  policies?: { key: string; name: string; approvers: number }[];
  /** Collects every DecideApproval the upstream receives. */
  decided?: { appId: string; id: string; decision: string; comment: string }[];
  /** Collects every ReviewBreakGlass. */
  reviewed?: { id: string; comment: string }[];
  /** Collects every PutPolicy document. */
  saved?: string[];
  /** Collects the draft and the sample of every SimulatePolicy. */
  simulated?: { document: string; resource: string; environment: string }[];
  /** DecideApproval and ReviewBreakGlass refuse with this message (the author deciding their own request, PLX-8003). */
  refusal?: string;
  failing?: boolean;
}

/** The library: ListLibrary*, versions, visibility, export/import, usages and adoptions (STU-080 to STU-086). */
export interface LibraryFixture {
  items: {
    id: string;
    kind: "component" | "template";
    key: string;
    name: string;
    description?: string;
    visibility: string;
    headVersion?: number;
    templateKind?: string;
    documentId?: string;
    createdByName?: string;
  }[];
  versions?: Record<string, { version: number; content?: string; note?: string }[]>;
  /** Collects the key and document of every CreateTemplate the upstream receives. */
  created?: { key: string; content: string }[];
  parameters?: { name: string; type: string; required: boolean }[];
  /** Instances per app that ListUsages reports. */
  usages?: number;
  /** Use sites that ListUsages reports, instead of \`usages\` anonymous ones. */
  sites?: { file: string; path: string }[];
  /** Public scan refusal: the message SetVisibility fails with. */
  scanRefusal?: string;
  conflicts?: { file: string; path: string; removedProps: string[] }[];
  /** The versions the app has adopted (ListComponentAdoptions). */
  adoptions?: { itemId: string; version: number }[];
  /** AdoptComponentVersion fails with this message. */
  adoptRefusal?: string;
  /** Records \`rpc:detail\` strings. */
  calls?: string[];
  failList?: boolean;
}

/** The publish flow (STU-100): one release request that moves through the states, and what the Studio sent. */
export interface ReleaseFixture {
  request: {
    id: string;
    state: string;
    /** The environment the request targets (default `env-dev`). */
    environmentId?: string;
    /** The request is open before Studio starts; otherwise it is listed only once Studio has created it. */
    open?: boolean;
    hold?: string;
    createdBy?: string;
    createdByName?: string;
    plugins: { pluginKey: string; reason: string }[];
    warnings?: string[];
    acknowledged?: string[];
    errors?: number;
    /** The plan the rollout step already holds. */
    rolloutPlan?: unknown;
    /** The publish jobs the build step recorded while they ran, as the server keeps them (build log row 190). */
    recorded?: { pluginKey: string; jobId: string }[];
  };
  /** The plan the rollout step sent, parsed. */
  plan?: unknown;
  /** The environment and channel the target step sent. */
  target?: { environmentId: string; channel: string };
  /** The visual diff job, when one was requested. */
  diff?: { state: string; error?: string };
  /** The RPCs received, in order, with the step they completed. */
  calls: string[];
  /** The acknowledge_warnings flag of each publish Studio started. */
  acknowledgeWarnings?: boolean[];
  /** Each publish Studio started, as `<plugin id>:<companion plugin ids>` (an empty id is the app bundle). */
  companions?: string[];
  /** AdvanceReleaseRequest is refused with this message (a server refusal, its code first). */
  refuseAdvance?: string;
  /** An error code RequestReleaseApproval refuses with, such as PLX-8062 from a server that requires the visual diff. */
  refuseApproval?: string;
  /** The state every publish job reports; "succeeded" when unset. */
  jobState?: string;
  /** Opening a request is refused with PLX-6200 until the session completes a step-up (SEC-103). */
  stepUp?: { done: boolean };
  /** How the build step read its jobs, call by call: "list" or "get". */
  jobReads?: string[];
  /** The idempotency keys of the publish jobs. */
  keys?: string[];
  /** The hashes of the images GetVisualDiffImage was asked for. */
  fetched?: string[];
  /** The approval ends rejected instead of moving on. */
  rejectApproval?: boolean;
  /** What the build evidence reads: the plugin versions per plugin id, the accessibility diagnostics and the document changes. */
  evidence?: {
    /** `released` is whether a release holds the version; true when unset. */
    versions: Record<string, { version: number; size: number; snapshot: string; released?: boolean }[]>;
    /** Per publish job id. */
    diagnostics?: Record<string, { code: string; message: string; severity: number }[]>;
    changes?: { path: string; change: string; patch: { op: string; path: string; value?: unknown }[] }[];
    /** The screens of the visual diff, with the hashes of their images. */
    screens?: { screen: string; before: string; after: string }[];
    /** CompareSnapshots fails. */
    failing?: boolean;
    /** The image hashes GetVisualDiffImage serves; others are not found. Every hash of the screens when absent. */
    images?: string[];
  };
}

const releaseOrder = ["select", "build", "reports", "diffs", "changelog", "target", "approval", "rollout", "release"];

/** The Releases area (STU-101): releases, their rollouts, the kill switches, and every mutation received as \`rpc:detail\`. */
export interface ReleasesFixture {
  releases: { sequence: number; notes?: string; rollbackOf?: number }[];
  rollouts?: {
    id: string;
    channel?: string;
    candidate: number;
    state: number;
    basisPoints: number;
    stages: number[];
    stageIndex?: number;
    lastCheck?: unknown;
  }[];
  killed?: string[];
  /** Switches of another scope than a plugin, as scope and target. */
  switches?: { scope: number; target: string }[];
  /** The channels of every environment beside `production`, and the release `production` serves. */
  channels?: string[];
  live?: number;
  /** The release the newest signed manifest of `production` names; that of `live` when absent. */
  signed?: number;
  /** The plugin versions of every release. */
  versions?: { pluginKey: string; version: number; bundleSha256: string }[];
  /** The server's refusal of a roll back or a kill switch, as its message. */
  refuseAction?: string;
  calls?: string[];
  failing?: boolean;
  /** The server's refusal of a promotion, as its message (e.g. a PLX-8001 approval hold). */
  refusePromote?: string;
}

/** The Experiments and flags area (STU-103): experiments with results, flags, and every mutation received as \`rpc:detail\`. */
export interface ExperimentsFixture {
  experiments: { id: string; key: string; state: number; definition?: unknown; winner?: string }[];
  flags?: {
    key: string;
    type: number;
    defaultJson: string;
    description?: string;
    segments?: { segment: string; valueJson: string }[];
  }[];
  calls?: string[];
  failing?: boolean;
  /** Creating, updating and deleting a flag are refused with this server reason, its code first. */
  refuseFlag?: string;
}

/** The functions of the Functions area (STU-110): versions, aliases, metrics, logs and stored-test results. */
export interface FunctionsFixture {
  functions: {
    name: string;
    version: number;
    placement?: string;
    testsPassed?: boolean;
    signed?: boolean;
    /** The assurance level the build declared; empty means the environment's default. */
    assurance?: string;
    /** What the build declared; absent for a version whose build recorded no declaration. */
    capabilities?: { http?: string[]; kv?: boolean; secrets?: string[]; functions?: string[]; claims?: boolean };
    /** The source the version was built from; defaults to \`src-<name>\`. */
    sourceId?: string;
  }[];
  aliases?: { name: string; version: number }[];
  metrics?: { invocations: number; errorsByKind?: Record<string, number>; p95?: number };
  /** A line with an environmentId is returned only for that environment. */
  logs?: { level: string; message: string; version?: number; environmentId?: string }[];
  tests?: { results: { name: string; passed: boolean; message: string }[] };
  /** Collects every SetAlias as `alias:version`. */
  calls?: string[];
  /** Collects the environment of every ListLogs. */
  logEnvironments?: string[];
  /** Collects the source of every RunTests. */
  testSources?: string[];
  failing?: boolean;
}

export interface UpstreamData {
  /** The text channel pages (STU-139 to STU-145). */
  ussd?: UssdFixture;
  /** The assistant (AI-005). */
  ai?: AiFixture;
  /** The administration of AI (AI-001). */
  aiAdmin?: AiAdminFixture;
  /** What the server's check of the whole app (ValidateDraft without a plugin) reports (#258, #259). */
  appDiagnostics?: { code: string; severity: number; file: string; path: string; message: string }[];
  /** Project import and export, the sample apps, the shell settings and onboarding (STU-024, STU-015, GEN-004). */
  projects?: ProjectsData;
  /** The analytics area's data (A24-A30): rollups per event name, funnels and error groups. */
  analytics?: AnalyticsFixture;
  /** The Plux Test runs reported for the app (TST-002). */
  testRuns?: TestRunsFixture;
  /** Names of the app's uploaded assets (ListAssets), e.g. translation-context screenshots. */
  assets?: string[];
  /** TrueType font assets of the app (`font-<n>`), listed after `assets`. */
  fontAssets?: string[];
  /**
   * SVG assets of the app (`svg-<n>`, custom icons), listed after `fontAssets`, with how far the server got compiling
   * each; `uploaded` gets the name of every upload, which is then listed too (build log rows 25, 39).
   */
  svgAssets?: { name: string; processing?: string; problem?: string }[];
  /**
   * The stored objects Studio may read, by path below `/v1/objects/` (`assets/s0`), as `createObjectStore` serves them;
   * `objectReads` gets every read, with the headers it sent.
   */
  objects?: Record<string, { type: string; body: BlobPart }>;
  objectReads?: { path: string; csrf: string | null; organization: string | null }[];
  uploaded?: string[];
  /** The font files of the host app the app lists; `updateApp` replaces them when it sets them. */
  hostFonts?: { family: string; assetId: string }[];
  experiments?: ExperimentsFixture;
  release?: ReleaseFixture;
  releases?: ReleasesFixture;
  functions?: FunctionsFixture;
  security?: SecurityData;
  approvals?: ApprovalsData;
  /** The administration and installation areas (STU-116). */
  admin?: AdminData;
  /** The dev session (DEV-002, DEV-011, DEV-020): paired devices, the pairing token, the event stream and what Studio sent. */
  devSession?: {
    devices: { id: string; name: string; connected: boolean }[];
    pairing?: { uri: string; code: string; expiresInSeconds: number };
    events?: DevEvent[];
    /** When set, the stream yields its events only after this resolves (a test orders them against Studio's own steps). */
    gate?: Promise<void>;
    /** Collects every SendCommand. */
    commands?: DevSessionServiceSendCommandRequest[];
    /** Collects the device filter of every ExportTrace. */
    exported?: string[][];
    /** The sessions CreateSession opens in turn, the last repeating; `s1` when unset. */
    sessions?: string[];
    /** Collects every session CreateSession opened. */
    created?: string[];
    /** Sessions whose watch ends with PLX-9200 after its backlog, as an ended session's does (#269). */
    ended?: string[];
  };
  /**
   * The person's phones signed in to the Plux Dev app and the requests to join a session (ADR-0104). `signIn` lists the
   * states GetPhoneSignIn answers in turn, the last repeating; `calls` records what Studio sends.
   */
  phones?: {
    phones: { id: string; name: string; platform: string }[];
    signIn: { state: PhoneSignInState; number?: number; phoneName?: string }[];
    joins?: Record<string, { state: DevJoinState; number: number; phoneName: string }>;
    /** The open requests ListJoinRequests answers; none when unset. */
    listed?: Record<string, { state: DevJoinState; number: number; phoneName: string }>;
    calls: string[];
  };
  library?: LibraryFixture;
  signedIn?: boolean;
  /**
   * The person's second factors and the device sign-ins they decide (SEC-100, CLI-002). `calls` records what Studio
   * sends; `refuse` names the PLX code a call answers with, as the server's refusals do.
   */
  identity?: {
    factors: { id: string; kind: string; label: string; confirmed: boolean }[];
    calls: string[];
    refuse?: Partial<Record<"register" | "delete" | "approve" | "deny", string>>;
  };
  /** The one open invitation (P4) and what accepting it sent: the invitation, the name and the password's length. */
  invitation?: { email: string; accepted: string[] };
  permissions?: string[];
  installationAdmin?: boolean;
  csrfToken?: string;
  memberships?: string[];
  stored?: {
    theme: string;
    language: string;
    density: string;
    mutedNotificationTypes?: string[];
    onboardingDismissed?: boolean;
    favouriteAppIds?: string[];
  };
  /** GetCurrentUser answers Unavailable this many times, as when the BFF cannot reach the server. */
  unreachable?: number;
  explained?: { permission: string; userId?: string; appId?: string; environment?: string }[];
  inbox?: { id: string; eventType: string; title?: string; link?: string; read: boolean }[];
  documents?: { kind: string; path: string; json: unknown }[];
  /** Someone else holds the plugin's editing lock: the editor is read-only. */
  lockHeldElsewhere?: boolean;
  /** Collects every PatchDocument the upstream receives (autosave, undo, redo). */
  sent?: { path: string; pluginId: string; stepId: string; ops: { op: string; path: string; value?: unknown }[] }[];
  /** PatchDocument is refused with PermissionDenied (autosave rejects the edit): for the listed paths, or for every path when none are given. */
  patchRefusal?: { message: string; paths?: readonly string[] };
  /** Collects every lock taken, by the plugin it names (empty for the app's own lock) and its scope. */
  acquired?: { pluginId: string; scope: string }[];
  /** What ListDocuments returns for the whole app (no plugin); defaults to `documents`. */
  /** The app's plugins (ids) and their documents, for ListPlugins and ListDocuments. */
  pluginDocuments?: Record<string, { kind: string; path: string; json: unknown }[]>;
  appDocuments?: { kind: string; path: string; json: unknown }[];
  /** Holds back the whole project's listing until it settles, as a large app's takes longer than the plugin's. */
  listingHeld?: Promise<void>;
  /** A production channel serves a release (STU-074). */
  productionRelease?: boolean;
  /** Collects every ApplyChangeSet the upstream receives. */
  changeSets?: ApplyChangeSetRequest[];
  /** The documents of the plugin's last published version (ListPluginVersions, GetSnapshot); none means never published. */
  published?: { path: string; json: unknown }[];
  /** The app canvas: ListPluginSummaries. */
  summaries?: {
    id: string;
    key: string;
    name: string;
    latestVersion?: number;
    bundleSize?: number;
    screens?: number;
    versions?: number;
    validationErrors?: number;
    functionsUsed?: string[];
    unpublishedChanges?: boolean;
    /** Who holds the plugin's editing lock; nobody when absent. */
    lockHolder?: string;
    description?: string;
    linksOut?: string[];
    linksIn?: string[];
    /** Seconds since the epoch of the newest version's publication. */
    publishedAt?: number;
  }[];
  /** The published versions per plugin ID, for ListPluginVersions on the app canvas (STU-031). */
  pluginVersions?: Record<string, { version: number; by: string; at: number }[]>;
  /** The plugin's history: ListSnapshots, GetSnapshot, CompareSnapshots and RestoreSnapshot (STU-069). */
  snapshots?: {
    id: string;
    revision: number;
    reason: string;
    author: string;
    editorSession?: string;
    /** The AI proposal the write came from. */
    proposal?: string;
    documents: { path: string; json: unknown }[];
  }[];
  /** The apps grid and the app settings (STU-020 to STU-025): replaces the apps that `creation` lists. */
  appsGrid?: AppsGridFixture;
  /** Collects the RestoreSnapshot calls. */
  restoredSnapshots?: { id: string; paths: string[] }[];
  /** Collects the paths of DeleteDocument calls and of PutDocument calls that create (revision zero). */
  deletedDocuments?: string[];
  createdDocuments?: string[];
  /** PutDocument answers with these codes, one per call and in order, before it stores anything again. */
  putFailures?: Code[];
  /** PutDocument of a new document is refused with this server reason, its code first. */
  putRefusal?: string;
  /**
   * Creating organisations, apps and plugins (STU-015). The created ones are listed afterwards and, for an
   * organisation, join the user's memberships. With this set, ListOrganizations returns only the user's memberships.
   */
  creation?: {
    /** Every create the upstream received: `organisation:<key>:<name>`, `app:<organizationId>:<key>:<name>`, `plugin:<appId>:<key>:<name>`. */
    calls: string[];
    /** The apps ListApps returns before any is created. */
    apps?: { id: string; key: string; name: string }[];
    /** A create is refused with PermissionDenied and this message, by kind. */
    refuse?: { organisation?: string; app?: string; plugin?: string };
  };
  /** Collects plugin RPCs the app canvas sends, as `delete:<id>` and `archive:<id>`. */
  pluginCalls?: string[];
  /** The app's trash, and the ids restored from it. */
  trash?: { id: string; kind: string; name: string }[];
  restored?: string[];
  /** A language server and a test runner behind the Rust editor (FN-033, FN-034); absent means the RPCs are unimplemented. */
  rust?: {
    /** Answers one client message (JSON text) with the messages the server sends back. */
    reply: (message: string) => string[];
    /** Every message the language server received, in order. */
    received?: string[];
    /** The test cases the runner reports, and the summary. */
    tests?: { results: { name: string; passed: boolean; message: string }[]; diagnostics?: string };
  };
  updates?: {
    paths: string[];
    theme: string;
    language: string;
    density: string;
    mutedNotificationTypes?: string[];
    onboardingDismissed?: boolean;
    favouriteAppIds?: string[];
  }[];
}

type LibraryItems = NonNullable<UpstreamData["library"]>;

function libraryList(lib: LibraryItems | undefined, kind: string, visibility: string, query: string) {
  if (lib?.failList === true) {
    throw new ConnectError("down", Code.Unavailable);
  }
  const items = (lib?.items ?? []).filter(
    (i) => i.kind === kind && (visibility === "" || i.visibility === visibility) && i.name.includes(query),
  );
  return { items: items.map((i) => ({ headVersion: 1, description: "", createdByName: "", ...i })) };
}

function libraryVersions(lib: LibraryItems | undefined, id: string) {
  const item = lib?.items.find((i) => i.id === id);
  if (item === undefined) {
    throw new ConnectError("missing", Code.NotFound);
  }
  return {
    item: { headVersion: 1, description: "", ...item },
    versions: (lib?.versions?.[id] ?? [{ version: 1 }]).map((v) => ({
      itemId: id,
      createdByName: "Ada",
      note: v.note ?? "",
      version: v.version,
      content: new TextEncoder().encode(v.content ?? "{}"),
    })),
  };
}

function libraryVisibility(lib: LibraryItems | undefined, kind: string, id: string, visibility: string) {
  lib?.calls?.push(`visibility:${kind}:${id}:${visibility}`);
  if (visibility === "public" && lib?.scanRefusal !== undefined) {
    throw new ConnectError(lib.scanRefusal, Code.FailedPrecondition);
  }
  return {};
}

/** An in-memory upstream for the shell: the same RPCs the BFF forwards. */
/**
 * Refuses a document write sent without an editing session, as the server does (document.checkSession): a write the
 * Studio sent without its lock session once passed here and failed on every server.
 */
function requireSession(session: string): void {
  if (session === "") {
    throw new ConnectError("an editing session is 1 to 128 characters", Code.InvalidArgument);
  }
}

/**
 * Refuses an undo step without the editor session it belongs to, as the server does (document.Tag.check, PLX-1005):
 * the app's translations and theme once saved their steps without one, and every server refused them.
 */
function requireStepSession(req: { readonly stepId: string; readonly editorSessionId: string }): void {
  if (req.stepId !== "" && req.editorSessionId === "") {
    throw new ConnectError("PLX-1005: an undo step needs an editor session", Code.InvalidArgument);
  }
}

/** A refusal as the server words it: the PLX code first (SRV-006). */
function refusal(code: string | undefined): void {
  if (code !== undefined) {
    throw new ConnectError(`${code}: refused`, code === "PLX-8031" ? Code.NotFound : Code.PermissionDenied);
  }
}

type StoredDoc = { kind: string; path: string; json: unknown };

/** The whole project in one listing, in path order, with each document's plugin, as the server lists it (#195). */
function projectListing(
  state: UpstreamData,
  created: ReadonlyMap<string, StoredDoc & { pluginId: string }>,
  patched: ReadonlyMap<string, StoredDoc>,
) {
  const all = new Map<string, StoredDoc & { pluginId: string }>();
  for (const d of state.appDocuments ?? []) {
    all.set(d.path, { ...d, pluginId: "" });
  }
  for (const [pluginId, list] of Object.entries(state.pluginDocuments ?? { "": state.documents ?? [] })) {
    for (const d of list) {
      all.set(d.path, { ...d, pluginId });
    }
  }
  for (const d of created.values()) {
    all.set(d.path, d);
  }
  return [...all.values()]
    .sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))
    .map((d) => {
      const shown = patched.get(d.path) ?? d;
      return create(DocumentSchema, {
        pluginId: d.pluginId,
        kind: shown.kind,
        path: shown.path,
        content: new TextEncoder().encode(JSON.stringify(shown.json)),
      });
    });
}

/** Factors and device sign-ins (SEC-100, CLI-002), over `state.identity`. */
function identityFactors(state: UpstreamData) {
  const id = () => {
    if (state.identity === undefined) {
      throw new ConnectError("no identity fixture", Code.Unimplemented);
    }
    return state.identity;
  };
  return {
    listFactors: () => ({ factors: id().factors }),
    beginWebAuthnRegistration: (req: { label: string }) => {
      const i = id();
      i.calls.push(`begin:${req.label}`);
      refusal(i.refuse?.register);
      i.factors.push({ id: "f-new", kind: "webauthn", label: req.label, confirmed: false });
      const options = {
        challenge: "AQ",
        rp: { id: "localhost", name: "Plux" },
        user: { id: "dTE", name: "ada", displayName: "Ada" },
        pubKeyCredParams: [{ type: "public-key", alg: -7 }],
      };
      return {
        factor: { id: "f-new", kind: "webauthn", label: req.label },
        optionsJson: new TextEncoder().encode(JSON.stringify(options)),
      };
    },
    finishWebAuthnRegistration: (req: {
      factorId: string;
      clientDataJson: Uint8Array;
      attestationObject: Uint8Array;
    }) => {
      const i = id();
      i.calls.push(
        `finish:${req.factorId}:${new TextDecoder().decode(req.clientDataJson)}:${req.attestationObject.length}`,
      );
      const f = i.factors.find((x) => x.id === req.factorId);
      if (f !== undefined) {
        f.confirmed = true;
      }
      return { factor: f };
    },
    deleteFactor: (req: { factorId: string }) => {
      const i = id();
      i.calls.push(`delete:${req.factorId}`);
      refusal(i.refuse?.delete);
      i.factors = i.factors.filter((x) => x.id !== req.factorId);
      return {};
    },
    approveDeviceAuthorization: (req: { userCode: string; organizationId: string }) => {
      const i = id();
      i.calls.push(`approve:${req.userCode}:${req.organizationId}`);
      refusal(i.refuse?.approve);
      return {};
    },
    denyDeviceAuthorization: (req: { userCode: string }) => {
      const i = id();
      i.calls.push(`deny:${req.userCode}`);
      refusal(i.refuse?.deny);
      return {};
    },
  };
}

/**
 * The object route (`/v1/objects/…`) of the in-memory server, with every object readable by the signed-in person only
 * (DEP-041): 403 without the session's CSRF token, and one 404 for an absent object and a call that names no
 * organisation.
 */
export function createObjectStore(state: UpstreamData): (url: string, init: RequestInit) => Promise<Response> {
  return async (url, init) => {
    const headers = new Headers(init.headers);
    const path = url.replace(/^\/api\/v1\/objects\//, "");
    const read = { path, csrf: headers.get(CSRF_HEADER), organization: headers.get(ORGANIZATION_HEADER) };
    state.objectReads?.push(read);
    if ((state.csrfToken ?? "") !== "" && read.csrf !== state.csrfToken) {
      return new Response("", { status: 403 });
    }
    const object = read.organization === null ? undefined : state.objects?.[path];
    return object === undefined
      ? new Response("404 page not found", { status: 404 })
      : new Response(object.body, { headers: { "Content-Type": object.type } });
  };
}

export function createUpstream(state: UpstreamData) {
  // Documents autosave changed, by path; the fixtures themselves stay as given.
  const patched = new Map<string, { kind: string; path: string; json: unknown }>();
  // Documents created by PutDocument, by path with their plugin: a later list returns them, as the server does.
  const created = new Map<string, { pluginId: string; kind: string; path: string; json: unknown }>();
  const stored = state.stored ?? { theme: "", language: "", density: "" };
  // What the creation RPCs made, so the lists and the memberships show it afterwards.
  const createdOrganisations: { id: string; key: string; name: string }[] = [];
  const createdApps = [...(state.creation?.apps ?? [{ id: "app1", key: "shop", name: "Shop" }])];
  const createdPlugins: NonNullable<UpstreamData["summaries"]> = [];
  const grid = state.appsGrid === undefined ? undefined : createAppsGrid(state.appsGrid);
  const summaries = grid ?? createAppsGrid({ apps: createdApps, calls: [] });
  const refuse = (kind: "organisation" | "app" | "plugin") => {
    const message = state.creation?.refuse?.[kind];
    if (message !== undefined) {
      throw new ConnectError(message, Code.PermissionDenied);
    }
  };
  return createRouterTransport(
    ({ service }) => {
      const admin = state.admin ?? {};
      service(IdentityService, {
        ...identityAdmin(admin),
        beginStepUp: () => {
          state.security?.stepUps?.push("begin");
          if (state.security?.noKey === true) {
            throw new ConnectError(
              "PLX-8033: a step-up needs a security key; register one first",
              Code.FailedPrecondition,
            );
          }
          return { requestId: "su-1", optionsJson: JSON.stringify({ challenge: "AQ", userVerification: "required" }) };
        },
        completeStepUp: (req) => {
          state.security?.stepUps?.push(`complete:${req.requestId}`);
          if (state.release?.stepUp !== undefined) {
            state.release.stepUp.done = true;
          }
          return {};
        },
        ...identityFactors(state),
        acceptInvitation: (req) => {
          state.invitation?.accepted.push(`${req.invitation}:${req.displayName}:${req.password.length}`);
          if (state.invitation === undefined) {
            throw new ConnectError("PLX-8002: the invitation is not valid", Code.InvalidArgument);
          }
          return {
            user: create(UserSchema, { id: "u9", displayName: req.displayName, email: state.invitation.email }),
          };
        },
        getCurrentUser: (_req, ctx) => {
          if (state.signedIn === false) {
            throw new ConnectError("no session", Code.Unauthenticated);
          }
          if (state.unreachable !== undefined && state.unreachable > 0) {
            state.unreachable -= 1;
            throw new ConnectError("HTTP 502", Code.Unavailable);
          }
          return create(GetCurrentUserResponseSchema, {
            user: create(UserSchema, { id: "u1", displayName: "Ada", email: "ada@example.org" }),
            memberships: [...(state.memberships ?? [orgA, orgB]), ...createdOrganisations.map((o) => o.id)].map((id) =>
              create(MemberSchema, { organizationId: id, userId: "u1" }),
            ),
            // As the server: permissions only for the organisation the call names.
            permissions: ctx.requestHeader.has(ORGANIZATION_HEADER) ? (state.permissions ?? []) : [],
            installationAdmin: state.installationAdmin ?? false,
            csrfToken: state.csrfToken ?? "",
          });
        },
      });
      service(OrgService, {
        ...orgAdmin(admin),
        createOrganization: (req) => {
          state.creation?.calls.push(`organisation:${req.key}:${req.name}`);
          refuse("organisation");
          const organization = { id: orgNew, key: req.key, name: req.name };
          createdOrganisations.push(organization);
          return { organization };
        },
        listOrganizations: () => {
          const member = new Set([...(state.memberships ?? [orgA, orgB]), ...createdOrganisations.map((o) => o.id)]);
          return {
            organizations: [
              create(OrganizationSchema, { id: orgA, key: "alpha", name: "Alpha Org" }),
              create(OrganizationSchema, { id: orgB, key: "beta", name: "Beta Org" }),
              ...createdOrganisations.map((o) => create(OrganizationSchema, o)),
            ].filter((o) => state.creation === undefined || member.has(o.id)),
          };
        },
      });
      // As the server: preferences are a person's in one organisation, so a call must name it.
      const inOrganisation = (header: Headers) => {
        if (!header.has(ORGANIZATION_HEADER)) {
          throw new ConnectError("this call acts in an organisation", Code.InvalidArgument);
        }
      };
      service(PreferencesService, {
        getPreferences: (_req, ctx) => {
          inOrganisation(ctx.requestHeader);
          return { preferences: create(PreferencesSchema, stored) };
        },
        getOnboarding: () => ({
          steps: state.projects?.onboarding ?? [
            { key: "create_app", done: true },
            { key: "edit_screen", done: true },
            { key: "pair_device", done: true },
            { key: "publish_release", done: true },
            { key: "invite_member", done: true },
          ],
        }),
        updatePreferences: (req, ctx) => {
          inOrganisation(ctx.requestHeader);
          Object.assign(stored, { ...req.preferences });
          state.updates?.push({ paths: req.updateMask?.paths ?? [], ...stored });
          return { preferences: create(PreferencesSchema, stored) };
        },
      });
      service(GovernanceService, {
        ...governanceAdmin(admin),
        explainAccess: (req) => {
          refuseAdmin(admin, "explainAccess");
          state.explained?.push({
            permission: req.permission,
            ...(req.userId !== "" && { userId: req.userId }),
            ...(req.appId !== "" && { appId: req.appId }),
            ...(req.environment !== "" && { environment: req.environment }),
          });
          return { decision: "deny", ...admin.explain };
        },
      });
      service(NotificationService, {
        listInbox: (req) => {
          const items = (state.inbox ?? []).filter((i) => !req.unreadOnly || !i.read);
          return {
            items: items.map((i) => create(InboxItemSchema, i)),
            unread: BigInt(items.filter((i) => !i.read).length),
          };
        },
        markRead: (req) => {
          for (const item of state.inbox ?? []) {
            if (req.ids.includes(item.id)) {
              item.read = true;
            }
          }
          return {};
        },
      });
      service(AppService, {
        getApp: (req) =>
          grid?.getApp(req.id) ?? {
            app: { id: "app1", name: "App", defaultPluginKey: "", hostFonts: state.hostFonts ?? [] },
          },
        listAppLimits: () => grid?.listAppLimits() ?? { limits: [] },
        updateApp: (req) => {
          const changed = grid?.updateApp(req);
          if (changed !== undefined) {
            return changed;
          }
          if (req.setHostFonts) {
            state.hostFonts = req.hostFonts.map((f) => ({ family: f.family, assetId: f.assetId }));
          }
          return {
            app: {
              id: req.id,
              name: req.name,
              defaultPluginKey: req.defaultPluginKey,
              hostFonts: state.hostFonts ?? [],
            },
          };
        },
        listEnvironments: () => ({
          environments: [
            { id: "env-prod", key: "production", production: true },
            { id: "env-dev", key: "development", production: false },
          ],
        }),
        listChannels: () => ({
          channels: [
            {
              id: "ch",
              environmentId: "env-prod",
              key: "production",
              releaseSequence: state.productionRelease === true ? 3n : BigInt(state.releases?.live ?? 0),
              signedReleaseSequence: BigInt(state.releases?.signed ?? state.releases?.live ?? 0),
            },
            ...(state.releases?.channels ?? []).map((key) => ({ id: `ch-${key}`, environmentId: "env-dev", key })),
          ],
        }),
        createApp: (req) => {
          state.creation?.calls.push(`app:${req.organizationId}:${req.key}:${req.name}`);
          refuse("app");
          const app = { id: `app-${req.key}`, key: req.key, name: req.name };
          createdApps.push(app);
          return { app: { ...app, organizationId: req.organizationId, defaultPluginKey: "", hostFonts: [] } };
        },
        listApps: (req) => (grid === undefined ? { apps: createdApps } : grid.listApps(req)),
        listTrash: () => ({ items: state.trash ?? [] }),
        restoreFromTrash: (req) => {
          state.restored?.push(req.id);
          return {};
        },
        ...appAdmin(admin),
      });
      service(TemplateService, {
        listLibraryTemplates: (req) => libraryList(state.library, "template", req.visibility, req.query),
        listTemplateVersions: (req) => libraryVersions(state.library, req.id),
        getTemplate: (req) => ({
          template: { id: req.id, name: req.id, parameters: state.library?.parameters ?? [] },
        }),
        createTemplate: (req) => {
          state.library?.calls?.push(`createTemplate:${req.draft?.key ?? ""}`);
          state.library?.created?.push({
            key: req.draft?.key ?? "",
            content: new TextDecoder().decode(req.draft?.content ?? new Uint8Array()),
          });
          return { item: { id: "newt" }, version: { version: 1 } };
        },
        instantiate: (req) => {
          state.library?.calls?.push(`instantiate:${req.templateId}:${req.key}:${req.session}`);
          return { created: [`plugins/p/pages/${req.key}.page.json`], diagnostics: [] };
        },
        setTemplateVisibility: (req) => libraryVisibility(state.library, "template", req.id, req.visibility),
        exportTemplate: (req) => {
          state.library?.calls?.push(`exportTemplate:${req.id}:${req.version}`);
          return { file: new TextEncoder().encode("{}"), fileName: `${req.id}.plux-template` };
        },
        importTemplate: (req) => {
          state.library?.calls?.push(`importTemplate:${req.file.length}`);
          return { item: { id: "imported", kind: "template", name: "Imported template" } };
        },
      });
      service(ComponentService, {
        listLibraryComponents: (req) => libraryList(state.library, "component", req.visibility, req.query),
        listComponentVersions: (req) => libraryVersions(state.library, req.id),
        setComponentVisibility: (req) => libraryVisibility(state.library, "component", req.id, req.visibility),
        exportComponent: (req) => {
          state.library?.calls?.push(`exportComponent:${req.id}:${req.version}`);
          return { file: new TextEncoder().encode("{}"), fileName: `${req.id}.plux-component` };
        },
        importComponent: (req) => {
          state.library?.calls?.push(`importComponent:${req.file.length}`);
          return { item: { id: "imported", kind: "component", name: "Imported component" } };
        },
        listUsages: () => ({
          usages:
            state.library?.sites?.map((l) => ({ kind: "node", pluginKey: "p", location: l })) ??
            Array.from({ length: state.library?.usages ?? 0 }, () => ({ kind: "node", pluginKey: "p" })),
        }),
        reviseComponent: (req) => {
          state.library?.calls?.push(`revise:${req.id}:${req.expectedVersion}:${req.draft?.content.length ?? 0}`);
          return { item: { id: req.id }, version: { version: req.expectedVersion + 1 } };
        },
        createComponent: (req) => {
          state.library?.calls?.push(`createComponent:${req.draft?.key ?? ""}`);
          return { item: { id: "newc" }, version: { version: 1 } };
        },
        listComponentAdoptions: () => ({ adoptions: state.library?.adoptions ?? [] }),
        adoptComponentVersion: (req) => {
          state.library?.calls?.push(`adopt:${req.appId}:${req.version}`);
          if (state.library?.adoptRefusal !== undefined) {
            throw new ConnectError(state.library.adoptRefusal, Code.FailedPrecondition);
          }
          return { conflicts: state.library?.conflicts ?? [] };
        },
      });
      service(PluginService, {
        createPlugin: (req) => {
          state.creation?.calls.push(`plugin:${req.appId}:${req.key}:${req.name}${req.starter ? ":starter" : ""}`);
          refuse("plugin");
          const plugin = { id: `plugin-${req.key}`, key: req.key, name: req.name };
          createdPlugins.push(plugin);
          return { plugin: create(PluginSchema, plugin) };
        },
        listPluginSummaries: () => ({
          summaries: [...(state.summaries ?? []), ...createdPlugins].map((p) => ({
            plugin: {
              id: p.id,
              key: p.key,
              name: p.name,
              latestVersion: BigInt(p.latestVersion ?? 0),
              description: p.description ?? "",
            },
            linksOut: p.linksOut ?? [],
            linksIn: p.linksIn ?? [],
            ...(p.publishedAt === undefined ? {} : { publishedAt: { seconds: BigInt(p.publishedAt), nanos: 0 } }),
            bundleSize: BigInt(p.bundleSize ?? 0),
            screens: BigInt(p.screens ?? 0),
            versions: BigInt(p.versions ?? 0),
            validationErrors: BigInt(p.validationErrors ?? 0),
            functionsUsed: p.functionsUsed ?? [],
            unpublishedChanges: p.unpublishedChanges ?? false,
            lockHolder: p.lockHolder ?? "",
          })),
        }),
        deletePlugin: (req) => {
          state.pluginCalls?.push(`delete:${req.id}`);
          return {};
        },
        archivePlugin: (req) => {
          state.pluginCalls?.push(`archive:${req.id}`);
          return {};
        },
        listPluginLimits: (req) => grid?.listPluginLimits(req.pluginId) ?? { limits: [] },
        listPlugins: () => ({
          plugins:
            state.appsGrid?.plugins !== undefined
              ? state.appsGrid.plugins.map((p) => create(PluginSchema, p))
              : Object.keys(state.pluginDocuments ?? {}).map((id) => create(PluginSchema, { id, key: id })),
        }),
        // The editing lock: free until taken, then held by the session that took it.
        getLock: (req) =>
          state.lockHeldElsewhere === true
            ? {
                lock: create(LockSchema, {
                  appId: req.appId,
                  pluginId: req.pluginId,
                  session: "another-tab",
                  holder: { kind: "user", id: "someone-else", display: "Ana" },
                  expiresAt: { seconds: BigInt(Math.floor(Date.now() / 1000) + 3600), nanos: 0 },
                }),
              }
            : {},
        acquireLock: (req) => {
          state.acquired?.push({ pluginId: req.pluginId, scope: req.scope });
          if (state.lockHeldElsewhere === true) {
            throw new ConnectError("the lock is held by someone else", Code.FailedPrecondition);
          }
          return {
            lock: create(LockSchema, {
              appId: req.appId,
              pluginId: req.pluginId,
              session: req.session,
              expiresAt: { seconds: BigInt(Math.floor(Date.now() / 1000) + 3600), nanos: 0 },
            }),
          };
        },
        renewLock: (req) => ({
          lock: create(LockSchema, {
            appId: req.appId,
            pluginId: req.pluginId,
            session: req.session,
            expiresAt: { seconds: BigInt(Math.floor(Date.now() / 1000) + 3600), nanos: 0 },
          }),
        }),
        releaseLock: () => ({}),
        // "Request edit" while someone else holds the lock: the holder is asked on their next heartbeat (SRV-041).
        requestLock: (req) => ({
          lock: create(LockSchema, {
            appId: req.appId,
            pluginId: req.pluginId,
            session: "another-tab",
            holder: { kind: "user", id: "someone-else", display: "Ana" },
            expiresAt: { seconds: BigInt(Math.floor(Date.now() / 1000) + 3600), nanos: 0 },
          }),
        }),
      });
      if (state.release !== undefined) {
        const jobView = (id: string) => ({
          id,
          state: state.release?.jobState ?? "succeeded",
          percent: 100,
          version: 1n,
          diagnostics: state.release?.evidence?.diagnostics?.[id] ?? [],
        });
        const startedJobs: string[] = [];
        service(ReleaseRequestService, releaseRequestHandlers(state.release));
        service(PublishService, {
          publish: (req, ctx) => {
            state.release?.keys?.push(ctx.requestHeader.get("Idempotency-Key") ?? "");
            state.release?.acknowledgeWarnings?.push(req.acknowledgeWarnings);
            state.release?.companions?.push(`${req.pluginId}:${req.companionPluginIds.join(",")}`);
            startedJobs.unshift(`job-${req.pluginId}`);
            return { job: { id: `job-${req.pluginId}`, state: "running", percent: 40 } };
          },
          getPublishJob: (req) => {
            state.release?.jobReads?.push("get");
            return { job: jobView(req.jobId) };
          },
          listPublishJobs: () => {
            state.release?.jobReads?.push("list");
            return { jobs: [...new Set(startedJobs)].map(jobView) };
          },
        });
      }
      service(ReleaseService, {
        ...releaseHandlers(state.releases),
        listPluginVersions: (req) => ({
          versions:
            state.pluginVersions?.[req.pluginId] !== undefined
              ? (state.pluginVersions[req.pluginId] ?? []).map((v) =>
                  create(PluginVersionSchema, {
                    id: `v${v.version}`,
                    pluginId: req.pluginId,
                    version: BigInt(v.version),
                    publishedBy: { kind: "user", id: "u", display: v.by },
                    createdAt: { seconds: BigInt(v.at), nanos: 0 },
                  }),
                )
              : state.release?.evidence !== undefined
                ? (state.release.evidence.versions[versionsKey(req)] ?? []).map((v) =>
                    create(PluginVersionSchema, {
                      id: `v${v.version}`,
                      version: BigInt(v.version),
                      bundleSize: BigInt(v.size),
                      sourceSnapshotId: v.snapshot,
                      released: v.released ?? true,
                    }),
                  )
                : state.published === undefined
                  ? []
                  : [
                      create(PluginVersionSchema, {
                        id: "v1",
                        version: 1n,
                        sourceSnapshotId: "snap-1",
                        released: true,
                      }),
                      create(PluginVersionSchema, {
                        id: "v0",
                        version: 0n,
                        sourceSnapshotId: "snap-0",
                        released: true,
                      }),
                    ],
        }),
      });
      service(AppProjectService, {
        ...projectsHandlers(state.projects ?? { calls: [] }, (app) => createdApps.push(app)),
        listAppSummaries: (req) => summaries.listAppSummaries(req),
        exportApp: (req) => {
          state.appsGrid?.calls.push(`export:${req.appId}`);
          return { filename: "app.plux", archive: new Uint8Array([80, 75]), sha256: "" };
        },
        duplicateApp: (req) => {
          state.appsGrid?.calls.push(`duplicate:${req.appId}:${req.key}:${req.name}`);
          return {
            app: { id: `app-${req.key}`, key: req.key, name: req.name },
            documents: 1,
            setupToDo: state.appsGrid?.setupToDo ?? [],
          };
        },
      });
      service(AssetService, {
        listAssets: (req) => ({
          assets: [
            ...(state.appsGrid?.assets?.[req.appId] ?? []).map((a) =>
              create(AssetSchema, {
                id: a.id,
                name: a.name,
                mediaType: a.mediaType,
                size: 1n,
                variants: [{ kind: "original", artifact: { urls: [a.url] } }],
              }),
            ),
            ...(state.assets ?? []).map((name, i) =>
              create(AssetSchema, { id: `asset-${i}`, name, mediaType: "image/png", size: 1n }),
            ),
            ...(state.fontAssets ?? []).map((name, i) =>
              create(AssetSchema, { id: `font-${i}`, name, mediaType: "font/ttf", size: 1n }),
            ),
            ...(state.svgAssets ?? []).map((a, i) =>
              create(AssetSchema, {
                id: `svg-${i}`,
                name: a.name,
                mediaType: "image/svg+xml",
                size: 1n,
                processing: a.processing ?? "ready",
                diagnostics: a.problem === undefined ? [] : [{ message: a.problem }],
                variants: [
                  { kind: "vector", artifact: { urls: [`https://plux.example/v1/objects/assets/v${i}`] } },
                  { kind: "original", artifact: { urls: [`https://plux.example/v1/objects/assets/s${i}`] } },
                ],
              }),
            ),
          ],
        }),
        beginAssetUpload: (req) => {
          state.uploaded?.push(req.name);
          // A font is listed with the fonts, as the server types a file from its bytes; anything else as an SVG.
          if (/\.(ttf|otf)$/.test(req.name)) {
            state.fontAssets = [...(state.fontAssets ?? []), req.name];
            return { uploadId: `up-${req.name}`, chunkSize: 1n << 20n };
          }
          state.svgAssets = [...(state.svgAssets ?? []), { name: req.name, processing: "pending" }];
          return { uploadId: `up-${req.name}`, chunkSize: 1n << 20n };
        },
        uploadAssetChunk: (req) => ({ received: req.offset + BigInt(req.chunk.length) }),
        finishAssetUpload: (req) => {
          const name = req.uploadId.replace(/^up-/, "");
          const i = (state.svgAssets ?? []).findIndex((a) => a.name === name);
          return i < 0 ? {} : { asset: { id: `svg-${i}`, name } };
        },
      });
      service(DocumentService, {
        validateDraft: () => ({
          diagnostics: (state.appDiagnostics ?? []).map((d) => ({
            code: d.code,
            severity: d.severity,
            message: d.message,
            location: { file: d.file, path: d.path },
          })),
        }),
        listSnapshots: () => ({
          snapshots: (state.snapshots ?? []).map((x) => ({
            id: x.id,
            revision: BigInt(x.revision),
            reason: x.reason,
            actor: { kind: "user", id: "u", display: x.author },
            editorSessionId: x.editorSession ?? "",
            proposalId: x.proposal ?? "",
            createdAt: { seconds: BigInt(1_700_000_000 + x.revision * 60), nanos: 0 },
          })),
        }),
        compareSnapshots: (req) => {
          const evidence = state.release?.evidence;
          if (evidence !== undefined) {
            if (evidence.failing === true) {
              throw new ConnectError("unavailable", Code.Unavailable);
            }
            return {
              changes: (evidence.changes ?? []).map((c) => ({
                path: c.path,
                change: c.change,
                patch: c.patch.map((o) => ({
                  op: o.op,
                  path: o.path,
                  value: o.value === undefined ? new Uint8Array() : new TextEncoder().encode(JSON.stringify(o.value)),
                })),
              })),
            };
          }
          const find = (id: string) => (state.snapshots ?? []).find((x) => x.id === id)?.documents ?? [];
          const [a, b] = [find(req.fromId), find(req.toId)];
          const paths = [...new Set([...a, ...b].map((d) => d.path))].sort();
          return {
            changes: paths.flatMap((path) => {
              const x = a.find((d) => d.path === path);
              const y = b.find((d) => d.path === path);
              const change = x === undefined ? "added" : y === undefined ? "removed" : "changed";
              return JSON.stringify(x?.json) === JSON.stringify(y?.json) ? [] : [{ path, change, patch: [] }];
            }),
          };
        },
        restoreSnapshot: (req) => {
          state.restoredSnapshots?.push({ id: req.id, paths: [...req.paths] });
          return { snapshotId: "restored" };
        },
        getSnapshot: (req) => ({
          documents: (req.id === "snap-1"
            ? (state.published ?? [])
            : ((state.snapshots ?? []).find((x) => x.id === req.id)?.documents ?? [])
          )
            .filter((d) => req.paths.length === 0 || req.paths.includes(d.path))
            .map((d) =>
              create(DocumentSchema, { path: d.path, content: new TextEncoder().encode(JSON.stringify(d.json)) }),
            ),
        }),
        // Autosave: applies the patch to the stored document and returns it one revision on.
        patchDocument: (req) => {
          requireSession(req.session);
          requireStepSession(req);
          const stored =
            patched.get(req.path) ??
            created.get(req.path) ??
            [...(state.documents ?? []), ...(state.appDocuments ?? [])].find((d) => d.path === req.path);
          const doc = stored === undefined ? undefined : { ...stored };
          const ops = req.patch.map((o) => ({
            op: o.op as JsonPatchOp["op"],
            path: o.path,
            ...(o.value.length > 0 && { value: JSON.parse(new TextDecoder().decode(o.value)) as JsonValue }),
          }));
          state.sent?.push({ path: req.path, pluginId: req.pluginId, stepId: req.stepId, ops });
          refusePatch(state.patchRefusal, req.path);
          if (doc !== undefined) {
            doc.json = applyPatch(doc.json as JsonValue, ops);
            patched.set(req.path, doc);
          }
          return {
            document: create(DocumentSchema, {
              kind: doc?.kind ?? "",
              path: req.path,
              revision: req.ifRevision + 1n,
              content: new TextEncoder().encode(JSON.stringify(doc?.json ?? {})),
            }),
          };
        },
        applyChangeSet: (req) => {
          state.changeSets?.push(req);
          return {};
        },
        // The document a restore brought back: found in the snapshots by path.
        putDocument: (req) => {
          requireSession(req.session);
          requireStepSession(req);
          refusePut(state);
          state.security?.putDocuments?.push({
            path: req.path,
            content: new TextDecoder().decode(req.content),
            ifRevision: req.ifRevision,
          });
          if (req.ifRevision === 0n) {
            state.createdDocuments?.push(req.path);
            try {
              const json = JSON.parse(new TextDecoder().decode(req.content)) as { kind?: unknown };
              const kind = typeof json.kind === "string" ? json.kind : "";
              created.set(req.path, { pluginId: req.pluginId, kind, path: req.path, json });
            } catch {
              // Not JSON: not a document the lists show.
            }
          }
          return {
            document: create(DocumentSchema, {
              pluginId: req.pluginId,
              path: req.path,
              revision: req.ifRevision + 1n,
              content: req.content,
            }),
          };
        },
        deleteDocument: (req) => {
          requireSession(req.session);
          state.deletedDocuments?.push(req.path);
          return {};
        },
        getDocument: (req) => {
          const found = [
            ...(state.snapshots ?? []).flatMap((x) => x.documents),
            ...(req.pluginId === "" ? (state.appDocuments ?? []) : []),
          ].find((d) => d.path === req.path);
          return {
            document:
              found === undefined
                ? undefined
                : create(DocumentSchema, {
                    pluginId: req.pluginId,
                    path: found.path,
                    revision: 1n,
                    content: new TextEncoder().encode(JSON.stringify(found.json)),
                  }),
          };
        },
        // The fixtures as autosave changed them, and the documents created since (a reload sees both, as on the server).
        listDocuments: async (req) => {
          if (req.allPlugins) {
            await state.listingHeld;
            return { documents: projectListing(state, created, patched) };
          }
          return {
            documents: [
              ...(req.pluginId === ""
                ? (state.appDocuments ?? state.documents ?? [])
                : (state.pluginDocuments?.[req.pluginId] ?? state.documents ?? [])
              ).map((d) => patched.get(d.path) ?? d),
              ...[...created.values()].filter((d) => d.pluginId === req.pluginId).map((d) => patched.get(d.path) ?? d),
            ].map((d) =>
              create(DocumentSchema, {
                pluginId: req.pluginId,
                kind: d.kind,
                path: d.path,
                content: new TextEncoder().encode(JSON.stringify(d.json)),
              }),
            ),
          };
        },
      });
      securityServices(service, state.security ?? {});
      optionalServices(service, state);
      testRunsServices(service, state.testRuns ?? { runs: [] });
      approvalsServices(service, state.approvals ?? {});
      service(FederationService, { ...federationAdmin(admin), listSignInProviders: () => ({ providers: [] }) });
      service(ComplianceService, complianceAdmin(admin));
      service(AuditService, auditAdmin(admin));
      if (state.analytics === undefined) {
        service(AnalyticsService, analyticsAdmin(admin));
      }
      service(LicenseService, licenseAdmin(admin));
      service(InstallationService, installationAdmin(admin));
      service(AiProviderService, aiProviderAdmin(state.aiAdmin ?? {}));
      ussdServices(service, state.ussd ?? {});
      // What accepting a proposal writes is there for the lists read afterwards.
      aiServices(service, state.ai ?? {}, (pluginId, path, json) => {
        const kind = (json as { kind?: string }).kind ?? "";
        created.set(path, { pluginId, kind, path, json });
      });
    },
    { transport: { interceptors: [ussdFailures(state.ussd ?? {})] } },
  );
}

/** Throws the refusal `UpstreamData.patchRefusal` describes when it covers `path`. */
function refusePut(state: UpstreamData): void {
  const failure = state.putFailures?.shift();
  if (failure !== undefined) {
    throw new ConnectError("put failed", failure);
  }
  if (state.putRefusal !== undefined) {
    throw new ConnectError(state.putRefusal, Code.AlreadyExists);
  }
}

function refusePatch(refusal: UpstreamData["patchRefusal"], path: string): void {
  if (refusal !== undefined && (refusal.paths === undefined || refusal.paths.includes(path))) {
    throw new ConnectError(refusal.message, Code.PermissionDenied);
  }
}

type DevSessionData = NonNullable<UpstreamData["devSession"]>;

/** The dev session service in memory: pairing, devices, commands, a fixed event stream and the trace export. */
function devSessionService(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  dev: DevSessionData,
) {
  let opened = 0;
  service(DevSessionService, {
    createSession: (req) => {
      // As the server: a session opens in a non-production environment of the app (DEV-002).
      if (req.environmentId !== "env-dev") {
        throw new ConnectError("the environment identifier is not valid", Code.InvalidArgument);
      }
      const ids = dev.sessions ?? ["s1"];
      const id = ids[Math.min(opened, ids.length - 1)] ?? "s1";
      opened += 1;
      dev.created?.push(id);
      return { session: { id } };
    },
    getPairing: () => ({
      pairing: {
        token: `token-${Date.now()}`,
        uri: dev.pairing?.uri ?? "plux-dev://pair?server=https%3A%2F%2Fstudio.example&token=t",
        code: dev.pairing?.code ?? "ABCD-2345",
        expiresAt: timestampFromMs(Date.now() + (dev.pairing?.expiresInSeconds ?? 120) * 1000),
      },
    }),
    listDevices: () => ({ devices: dev.devices.map((d) => create(DevDeviceSchema, d)) }),
    sendCommand: (req) => {
      dev.commands?.push(req);
      return { commandId: "c1", deviceIds: req.deviceId === "" ? dev.devices.map((d) => d.id) : [req.deviceId] };
    },
    async *watchEvents(req, ctx) {
      await dev.gate;
      for (const event of dev.events ?? []) {
        if (req.deviceIds.length === 0 || req.deviceIds.includes(event.deviceId)) {
          yield { event };
        }
      }
      if (dev.ended?.includes(req.sessionId)) {
        throw new ConnectError("PLX-9200: the dev session has ended", Code.FailedPrecondition);
      }
      // As the server does once the backlog is out: the stream is open, events or not.
      yield {};
      await new Promise<void>((resolve) => ctx.signal.addEventListener("abort", () => resolve()));
    },
    exportTrace: (req) => {
      dev.exported?.push([...req.deviceIds]);
      return { trace: new Uint8Array([31, 139]), eventCount: 0n };
    },
  });
}

type PhonesData = NonNullable<UpstreamData["phones"]>;

/** The phone service in memory: a sign-in that answers its states in turn, the phones, and the join requests. */
function devPhoneService(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  ph: PhonesData,
) {
  let step = 0;
  service(DevPhoneService, {
    createPhoneSignIn: () => {
      ph.calls.push("create");
      return {
        signInId: "si1",
        link: "plux-dev://signin?server=https%3A%2F%2Fstudio.example&grant=g",
        expiresAt: timestampFromMs(Date.now() + 60_000),
      };
    },
    getPhoneSignIn: () => {
      const s = ph.signIn[Math.min(step, ph.signIn.length - 1)];
      step += 1;
      return { state: s?.state ?? PhoneSignInState.WAITING, number: s?.number ?? 0, phoneName: s?.phoneName ?? "" };
    },
    cancelPhoneSignIn: (req) => {
      ph.calls.push(`cancel:${req.signInId}`);
      return {};
    },
    listPhones: () => ({ phones: ph.phones.map((p) => create(DevPhoneSchema, p)) }),
    revokePhone: (req) => {
      ph.calls.push(`revoke:${req.phoneId}`);
      ph.phones = ph.phones.filter((p) => p.id !== req.phoneId);
      return {};
    },
    getJoinRequest: (req) => {
      const j = ph.joins?.[req.requestId];
      if (j === undefined) {
        throw new ConnectError("no such join request", Code.NotFound);
      }
      return { sessionId: "s1", ...j };
    },
    denyJoinRequest: (req) => {
      ph.calls.push(`deny:${req.requestId}`);
      return {};
    },
    allowJoinRetry: (req) => {
      ph.calls.push(`retry:${req.requestId}`);
      return {};
    },
    listJoinRequests: () => ({
      requests: Object.entries(ph.listed ?? {}).map(([requestId, j]) => ({
        requestId,
        sessionId: "s1",
        ...j,
        expiresAt: timestampFromMs(Date.now() + 60_000),
      })),
    }),
  });
}

type Rust = NonNullable<UpstreamData["rust"]>;

/** The language-server stream and the test runner of the Rust editor, in memory. */
function rustServices(service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"], rust: Rust) {
  const outbox: Uint8Array[] = [];
  let wake: (() => void) | undefined;
  service(LanguageServerService, {
    async *open() {
      yield {
        event: {
          case: "opened",
          value: { sessionId: "s1", rootUri: "file:///workspace/functions/x/", sessionSeconds: 60 },
        },
      };
      for (;;) {
        const next = outbox.shift();
        if (next !== undefined) {
          yield { event: { case: "message", value: next } };
        } else {
          await new Promise<void>((resolve) => {
            wake = resolve;
          });
        }
      }
    },
    send(req) {
      const text = new TextDecoder().decode(req.message);
      rust.received?.push(text);
      for (const r of rust.reply(text)) {
        outbox.push(new TextEncoder().encode(r));
      }
      wake?.();
      return {};
    },
  });
  service(FunctionAdminService, {
    async *runTests() {
      for (const r of rust.tests?.results ?? []) {
        yield { event: { case: "result", value: r } };
      }
      const results = rust.tests?.results ?? [];
      yield {
        event: {
          case: "finished",
          value: {
            passed: results.filter((r) => r.passed).length,
            failed: results.filter((r) => !r.passed).length,
            diagnostics: new TextEncoder().encode(rust.tests?.diagnostics ?? ""),
          },
        },
      };
    },
  });
}

/** The gateway's part of the security-admin RPCs (build log row 199), in memory: what it holds and each change. */
function gatewayAdmin(data: SecurityData): Partial<ServiceImpl<typeof SecurityAdminService>> {
  const refuse = () => {
    if (data.gateway?.refuse !== undefined) {
      throw new ConnectError(data.gateway.refuse, Code.InvalidArgument);
    }
  };
  const g = () => {
    if (data.gateway === undefined) {
      throw new ConnectError("no gateway fixture", Code.Unimplemented);
    }
    return data.gateway;
  };
  return {
    listUpstreams: (req) => ({ upstreams: g().upstreams.filter((u) => u.environmentId === req.environmentId) }),
    createUpstream: (req) => {
      refuse();
      const upstream = { ...(req.upstream as GatewayUpstream), id: `up-${g().upstreams.length + 1}` };
      g().upstreams.push(upstream);
      g().calls.push(`create:${upstream.name}`);
      return { upstream };
    },
    updateUpstream: (req) => {
      const upstream = req.upstream as GatewayUpstream;
      g().upstreams = g().upstreams.map((u) => (u.id === upstream.id ? upstream : u));
      g().calls.push(`update:${upstream.name}`);
      return { upstream };
    },
    deleteUpstream: (req) => {
      g().upstreams = g().upstreams.filter((u) => u.id !== req.id);
      g().calls.push(`delete:${req.id}`);
      return {};
    },
    listConfigValues: () => ({ values: g().values.map((v) => (v.sensitive ? { ...v, value: "" } : v)) }),
    setConfigValue: (req) => {
      refuse();
      const value = { ...(req.value as GatewayValue), version: (req.expectedVersion ?? 0n) + 1n };
      g().values = [...g().values.filter((v) => v.key !== value.key), value];
      g().calls.push(`set:${value.key}:${String(req.expectedVersion ?? "")}`);
      return { value: { ...value, value: value.sensitive ? "" : value.value } };
    },
    deleteConfigValue: (req) => {
      g().values = g().values.filter((v) => v.key !== req.key);
      g().calls.push(`unset:${req.key}`);
      return {};
    },
    getUserIdentityProvider: () => {
      const provider = g().provider;
      if (provider === undefined) {
        throw new ConnectError("no provider", Code.NotFound);
      }
      return { provider };
    },
    setUserIdentityProvider: (req) => {
      g().provider = req.provider as GatewayProvider;
      g().calls.push(`provider:${req.provider?.issuer ?? ""}`);
      return {};
    },
    deleteUserIdentityProvider: () => {
      g().provider = undefined;
      g().calls.push("provider:removed");
      return {};
    },
  };
}

/** The device, security-admin and manifest RPCs of the Devices and security area, in memory. */
function securityServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  data: SecurityData,
) {
  const fail = () => {
    if (data.failing === true) {
      throw new ConnectError("unavailable", Code.Unavailable);
    }
  };
  const device = (d: NonNullable<SecurityData["devices"]>[number]) =>
    create(DeviceSchema, {
      id: d.id,
      platform: d.platform,
      hostBuild: d.hostBuild,
      assuranceLevel: d.assuranceLevel,
      keyStorage: d.keyStorage ?? KeyStorage.UNSPECIFIED,
      installedSequence: d.installedSequence ?? 0n,
      ...(d.revoked === true && { revokedAt: { seconds: 1n, nanos: 0 } }),
    });
  service(DeviceService, {
    listDevices: () => {
      fail();
      return { devices: (data.devices ?? []).map(device) };
    },
    getDevice: (req) => {
      fail();
      const found = (data.devices ?? []).find((d) => d.id === req.id);
      return { device: found === undefined ? undefined : device(found) };
    },
    revokeDevice: (req) => {
      data.revoked?.push({ deviceId: req.deviceId, reason: req.reason });
      const found = (data.devices ?? []).find((d) => d.id === req.deviceId);
      if (found !== undefined) {
        found.revoked = true;
      }
      return { device: found === undefined ? undefined : device(found) };
    },
  });
  service(SecurityAdminService, {
    getEffectiveSecurityConfig: () => {
      fail();
      return {
        profile: data.profile ?? "standard",
        version: BigInt(data.version ?? 1),
        effectiveJson: new TextEncoder().encode(JSON.stringify(data.settings ?? {})),
        overridesJson: new TextEncoder().encode(JSON.stringify(data.overrides ?? {})),
      };
    },
    ...gatewayAdmin(data),
    setSecurityConfig: (req) => {
      data.profiles?.push({
        profile: req.profile,
        environmentId: req.environmentId,
        expectedVersion: req.expectedVersion,
        overrides: new TextDecoder().decode(req.overridesJson),
      });
      data.profile = req.profile;
      return { version: req.expectedVersion + 1n };
    },
  });
  service(ManifestService, {
    getRootKeys: () => {
      fail();
      return { keys: data.keys ?? [], roots: Array.from({ length: data.roots ?? 0 }, () => new Uint8Array()) };
    },
  });
}

const releaseHash = "c0ffee00c0ffee00c0ffee00";

/**
 * The builds a release fixture's request shows: one succeeded build per plugin once built, else the jobs the build step
 * recorded while they run (build log row 190).
 */
function buildsView(r: ReleaseFixture["request"], built: boolean, jobState: string | undefined) {
  if (built) {
    return r.plugins.map((p) => ({
      pluginKey: p.pluginKey,
      jobId: `job-${p.pluginKey}`,
      state: "succeeded",
      version: 1n,
      bundleSha256: "ab".repeat(16),
      errors: r.errors ?? 0,
      warnings: r.warnings ?? [],
    }));
  }
  return (r.recorded ?? []).map((b) => ({
    pluginKey: b.pluginKey,
    jobId: b.jobId,
    state: jobState ?? "succeeded",
    version: 0n,
    bundleSha256: "",
    errors: 0,
    warnings: [],
  }));
}

function refused(code: string): never {
  throw new ConnectError(`${code} refused`, Code.FailedPrecondition);
}

/** The key of a versions listing in a release fixture: the plugin, or the app bundle's as `app:<appId>` (#197). */
function versionsKey(req: { readonly pluginId: string; readonly appId: string }): string {
  return req.pluginId === "" ? `app:${req.appId}` : req.pluginId;
}

/** The release request state machine of ReleaseRequestService, as far as the Studio needs it. */
function releaseRequestHandlers(fx: ReleaseFixture): Partial<ServiceImpl<typeof ReleaseRequestService>> {
  const r = fx.request;
  // The revision a refreeze raises, as the server does: it always starts a new one (#192).
  let revision = 1;
  // As the server lists it: an open request exists once it was created (or the test says it was open already).
  let exists = r.open === true;
  const view = () => {
    const built = releaseOrder.indexOf(r.state) > 1 || ["released", "rejected"].includes(r.state);
    return {
      id: r.id,
      appId: "app1",
      environmentId: r.environmentId ?? "env-dev",
      channel: "production",
      state: r.state,
      hold: r.hold ?? "",
      revision: BigInt(revision),
      plugins: r.plugins,
      builds: buildsView(r, built, fx.jobState),
      acknowledged: r.acknowledged ?? [],
      rolloutPlan: new TextEncoder().encode(r.rolloutPlan === undefined ? "" : JSON.stringify(r.rolloutPlan)),
      contentHash: built ? releaseHash : "",
      createdBy: r.createdBy ?? "u1",
      createdByName: r.createdByName ?? "Ada",
      releaseSequence: r.state === "released" ? 7n : 0n,
      approvedHash: releaseOrder.indexOf(r.state) > 6 ? releaseHash : "",
    };
  };
  const move = (to: string) => {
    r.state = to;
    return { request: view() };
  };
  /** Keeps what a reports, target or rollout step sent, as the tests read it. */
  const note = (step: AdvanceReleaseRequestRequest["step"]) => {
    if (step.case === "reports") {
      r.acknowledged = step.value.acknowledgedWarnings;
    }
    if (step.case === "target") {
      fx.target = { environmentId: step.value.environmentId, channel: step.value.channel };
      r.environmentId = step.value.environmentId;
    }
    if (step.case === "rollout") {
      fx.plan = JSON.parse(new TextDecoder().decode(step.value.plan));
    }
  };
  return {
    createReleaseRequest: (req) => {
      if (fx.stepUp !== undefined && !fx.stepUp.done) {
        fx.calls.push("create:refused");
        throw new ConnectError(
          "PLX-6200: release.publish needs a security key confirmed in the last 5 minutes",
          Code.PermissionDenied,
        );
      }
      fx.calls.push(`create:${req.plugins.map((p) => p.pluginKey).join(",")}`);
      exists = true;
      return { request: view(), existing: false };
    },
    listReleaseRequests: () => ({ requests: exists && r.state !== "released" ? [view()] : [] }),
    getReleaseRequest: () => ({
      request: view(),
      visualDiff: fx.diff && {
        id: "vd1",
        state: fx.diff.state,
        error: fx.diff.error ?? "",
        contentHash: releaseHash,
        screens: (fx.evidence?.screens ?? [{ screen: "main", before: "", after: "aa" }]).map((x) => ({
          pluginKey: "home",
          screen: x.screen,
          device: "phone",
          beforeSha256: x.before,
          afterSha256: x.after,
          changed: true,
        })),
      },
    }),
    getVisualDiffImage: (req) => {
      fx.fetched = [...(fx.fetched ?? []), req.sha256];
      const served = fx.evidence?.images ?? (fx.evidence?.screens ?? []).flatMap((x) => [x.before, x.after]);
      if (!served.includes(req.sha256)) {
        throw new ConnectError("no such image in this visual diff", Code.NotFound);
      }
      return { png: new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) };
    },
    advanceReleaseRequest: (req) => {
      if (req.expectedState !== r.state) {
        refused("PLX-8060");
      }
      if (fx.refuseAdvance !== undefined) {
        throw new ConnectError(fx.refuseAdvance, Code.FailedPrecondition);
      }
      fx.calls.push(`advance:${r.state}`);
      if (req.step.case === "builds") {
        // The server keeps the jobs and stays at the build step until every one has succeeded.
        r.recorded = req.step.value.builds.map((b) => ({ pluginKey: b.pluginKey, jobId: b.jobId }));
        if ((fx.jobState ?? "succeeded") !== "succeeded") {
          return { request: view() };
        }
      }
      note(req.step);
      // The visual diff is parked (ADR-0113): the server's diffs step and approval do not wait for a render.
      return move(releaseOrder[releaseOrder.indexOf(r.state) + 1] ?? "released");
    },
    refreezeReleaseRequest: () => {
      fx.calls.push("refreeze");
      revision += 1;
      return move("build");
    },
    requestVisualDiff: () => {
      fx.calls.push("diff");
      fx.diff = { state: "succeeded" };
      return { job: { id: "vd1", state: "succeeded", contentHash: releaseHash } };
    },
    requestReleaseApproval: () => {
      fx.calls.push("approval");
      if (fx.refuseApproval !== undefined) {
        refused(fx.refuseApproval);
      }
      return move(fx.rejectApproval ? "rejected" : "rollout");
    },
    completeReleaseRequest: () => {
      fx.calls.push("complete");
      return move("released");
    },
    cancelReleaseRequest: () => {
      fx.calls.push("cancel");
      return move("cancelled");
    },
  };
}
const releaseOf = (r: ReleasesFixture["releases"][number]) =>
  create(ReleaseSchema, {
    id: `rel-${r.sequence}`,
    sequence: BigInt(r.sequence),
    notes: r.notes ?? "",
    rollbackOf: BigInt(r.rollbackOf ?? 0),
    createdAt: timestampFromMs(1_700_000_000_000),
  });

/** The ReleaseService reads of the Releases area; empty without a fixture. */
function releaseHandlers(data: ReleasesFixture | undefined) {
  const fail = () => {
    if (data?.failing === true) {
      throw new ConnectError("unavailable", Code.Unavailable);
    }
  };
  return {
    listReleases: () => {
      fail();
      return { releases: (data?.releases ?? []).map(releaseOf) };
    },
    getRelease: (req: { sequence: bigint }) => {
      fail();
      const found = data?.releases.find((r) => BigInt(r.sequence) === req.sequence);
      if (found === undefined) {
        throw new ConnectError("PLX-8031 the release does not exist", Code.NotFound);
      }
      return {
        release: releaseOf(found),
        versions: (data?.versions ?? []).map((v) => ({ id: v.pluginKey, ...v, version: BigInt(v.version) })),
      };
    },
    getChangelog: () => ({ entries: [{ kind: "page", change: "added", pluginKey: "loans", name: "home" }], notes: "" }),
    rollbackRelease: (req: { toSequence: bigint; channelKey: string }) => {
      data?.calls?.push(`rollback:${req.toSequence}:${req.channelKey}`);
      if (data?.refuseAction !== undefined) {
        throw new ConnectError(data.refuseAction, Code.FailedPrecondition);
      }
      return { release: releaseOf({ sequence: 1 + Math.max(0, ...(data?.releases ?? []).map((r) => r.sequence)) }) };
    },
    promoteRelease: (req: { sequence: bigint; environmentId: string; channelKey: string }) => {
      data?.calls?.push(`promote:${req.sequence}:${req.environmentId}:${req.channelKey}`);
      if (data?.refusePromote !== undefined) {
        throw new ConnectError(data.refusePromote, Code.FailedPrecondition);
      }
      const found = data?.releases.find((r) => BigInt(r.sequence) === req.sequence);
      return { release: found === undefined ? undefined : releaseOf(found) };
    },
  };
}

/** The services a test registers only when it gives their fixture. */
function optionalServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  state: UpstreamData,
) {
  if (state.analytics !== undefined) {
    analyticsAreaServices(service, state.analytics);
  }
  if (state.devSession !== undefined) {
    devSessionService(service, state.devSession);
  }
  if (state.phones !== undefined) {
    devPhoneService(service, state.phones);
  }
  if (state.rust !== undefined) {
    rustServices(service, state.rust);
  }
  if (state.releases !== undefined) {
    releasesServices(service, state.releases);
  }
  if (state.functions !== undefined) {
    functionsServices(service, state.functions);
  }
  if (state.experiments !== undefined) {
    experimentsServices(service, state.experiments);
  }
}

/** The rollout and control RPCs of the Releases area, in memory. */
function releasesServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  data: ReleasesFixture,
) {
  const rollout = (r: NonNullable<ReleasesFixture["rollouts"]>[number]) =>
    create(RolloutSchema, {
      id: r.id,
      environmentKey: "development",
      channel: r.channel ?? "production",
      candidateSequence: BigInt(r.candidate),
      state: r.state,
      basisPoints: r.basisPoints,
      stageIndex: r.stageIndex ?? 0,
      stages: r.stages.map((basisPoints) => ({ basisPoints })),
      lastCheck: new TextEncoder().encode(r.lastCheck === undefined ? "" : JSON.stringify(r.lastCheck)),
    });
  const find = (id: string) => {
    const found = (data.rollouts ?? []).find((r) => r.id === id);
    return { rollout: found === undefined ? undefined : rollout(found) };
  };
  const act = (name: string, id: string, detail = "") => {
    data.calls?.push(`${name}:${id}${detail}`);
    return find(id);
  };
  service(RolloutService, {
    listRollouts: () => ({ rollouts: (data.rollouts ?? []).map(rollout) }),
    pauseRollout: (req) => act("pause", req.id),
    resumeRollout: (req) => act("resume", req.id),
    advanceRollout: (req) => act("advance", req.id),
    abortRollout: (req) => act("abort", req.id),
    rescheduleRollout: (req) => act("reschedule", req.id, req.clearEndAt ? ":clear" : ":end"),
  });
  const control = () => create(ControlSchema, { killSwitchPlugins: data.killed ?? [] });
  service(ControlService, {
    getControl: () => ({ control: control() }),
    getControlDocument: () => ({
      document: {
        killSwitches: [
          ...(data.killed ?? []).map((target) => ({ scope: KillSwitchScope.PLUGIN, target })),
          ...(data.switches ?? []),
        ],
      },
    }),
    setKillSwitch: (req) => {
      if (data.refuseAction !== undefined) {
        throw new ConnectError(data.refuseAction, Code.FailedPrecondition);
      }
      data.calls?.push(`kill:${req.killSwitch?.target}${req.channelKey === "production" ? "" : `:${req.channelKey}`}`);
      data.killed = [...(data.killed ?? []), req.killSwitch?.target ?? ""];
      return {};
    },
    clearKillSwitch: (req) => {
      data.calls?.push(`unkill:${req.killSwitch?.target}`);
      data.killed = (data.killed ?? []).filter((k) => k !== req.killSwitch?.target);
      data.switches = (data.switches ?? []).filter(
        (k) => k.target !== req.killSwitch?.target || k.scope !== req.killSwitch.scope,
      );
      return {};
    },
  });
}

/** The experiment and flag RPCs of the Experiments area, in memory. */
function experimentsServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  data: ExperimentsFixture,
) {
  const view = (x: ExperimentsFixture["experiments"][number]) => ({
    id: x.id,
    key: x.key,
    state: x.state,
    winner: x.winner ?? "",
    definitionJson: JSON.stringify(x.definition ?? {}),
  });
  const find = (id: string) => data.experiments.find((x) => x.id === id);
  const guard = () => {
    if (data.failing === true) {
      throw new ConnectError("failing", Code.Internal);
    }
  };
  const mean = (variant: string, value: number) => ({ variant, subjects: 500n, mean: value });
  const result = (event: string) => ({
    event,
    means: [mean("control", 0.1), mean("bold", 0.12)],
    comparisons: [{ variant: "bold", diff: 0.02, lower: 0.01, upper: 0.03, pValue: 0.01, improved: true }],
  });
  service(ExperimentService, {
    listExperiments: (req) => {
      guard();
      return { experiments: data.experiments.filter((x) => req.state === 0 || x.state === req.state).map(view) };
    },
    getExperiment: (req) => ({ experiment: view(find(req.id) ?? { id: req.id, key: "", state: 1 }) }),
    createExperiment: (req) => {
      const doc = JSON.parse(new TextDecoder().decode(req.document)) as { key: string };
      if (doc.key === "taken") {
        throw new ConnectError('PLX-1101: the environment already has an experiment "taken"', Code.AlreadyExists);
      }
      data.calls?.push(`create:${doc.key}:${new TextDecoder().decode(req.document)}`);
      return { experiment: view({ id: "exp-new", key: doc.key, state: 1 }) };
    },
    startExperiment: (req) => {
      if (find(req.id)?.key === "moneyFlow") {
        throw new ConnectError(
          `PLX-8001: experiment:${req.id} needs approval (policy money-experiments); request r1 was opened`,
          Code.FailedPrecondition,
        );
      }
      data.calls?.push(`start:${req.id}`);
      return { experiment: view({ id: req.id, key: "", state: 2 }) };
    },
    stopExperiment: (req) => {
      data.calls?.push(`stop:${req.id}`);
      return { experiment: view({ id: req.id, key: "", state: 3 }) };
    },
    promoteExperiment: (req) => {
      data.calls?.push(`ship:${req.id}:${req.variant}:${req.label}`);
      return { publishJobId: "job-1" };
    },
    getResults: (req) => {
      if (find(req.id)?.key === "early") {
        throw new ConnectError(
          'PLX-8201: variant "control" of experiment "early" has 0 of the 500 subjects needed before a result is read',
          Code.FailedPrecondition,
        );
      }
      return {
        experimentId: req.id,
        sampleRatioMismatch: find(req.id)?.key === "mismatch",
        variants: [
          { name: "control", control: true, subjects: 500n, share: 0.5 },
          { name: "bold", subjects: 500n, share: 0.5 },
        ],
        primary: result("purchase"),
        primaries: find(req.id)?.key === "multi" ? [result("purchase"), result("signup")] : [],
      };
    },
  });
  const flag = (f: NonNullable<ExperimentsFixture["flags"]>[number]) => ({
    id: `flag-${f.key}`,
    key: f.key,
    type: f.type,
    defaultJson: f.defaultJson,
    description: f.description ?? "",
    segments: f.segments ?? [],
  });
  const refuseFlag = () => {
    if (data.refuseFlag !== undefined) {
      throw new ConnectError(data.refuseFlag, Code.InvalidArgument);
    }
  };
  service(FlagService, {
    listFlags: () => ({ flags: (data.flags ?? []).map(flag) }),
    createFlag: (req) => {
      refuseFlag();
      data.calls?.push(`createFlag:${req.key}:${req.spec?.defaultJson}`);
      const segments = req.spec?.segments ?? [];
      if (segments.length > 0) {
        data.calls?.push(`segments:${req.key}:${segments.map((s) => `${s.segment}=${s.valueJson}`).join(",")}`);
      }
      data.flags = [
        ...(data.flags ?? []),
        { key: req.key, type: req.spec?.type ?? 1, defaultJson: req.spec?.defaultJson ?? "", segments },
      ];
      return {};
    },
    updateFlag: (req) => {
      refuseFlag();
      data.calls?.push(`updateFlag:${req.key}:${req.spec?.defaultJson}`);
      const segments = req.spec?.segments ?? [];
      if (segments.length > 0) {
        data.calls?.push(`segments:${req.key}:${segments.map((s) => `${s.segment}=${s.valueJson}`).join(",")}`);
      }
      data.flags = (data.flags ?? []).map((f) =>
        f.key === req.key ? { ...f, defaultJson: req.spec?.defaultJson ?? f.defaultJson, segments } : f,
      );
      return {};
    },
    deleteFlag: (req) => {
      refuseFlag();
      data.calls?.push(`deleteFlag:${req.key}`);
      data.flags = (data.flags ?? []).filter((f) => f.key !== req.key);
      return {};
    },
  });
}

/** The approval and break-glass RPCs of the Approvals area, in memory. */
function approvalsServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  data: ApprovalsData,
) {
  const fail = () => {
    if (data.failing === true) {
      throw new ConnectError("unavailable", Code.Unavailable);
    }
  };
  const request = (r: NonNullable<ApprovalsData["requests"]>[number]) =>
    create(ApprovalRequestSchema, {
      id: r.id,
      appId: r.appId,
      status: r.status,
      requestedBy: r.requestedBy,
      summary: r.summary,
      subject: r.subject ?? "release:12",
      resource: r.resource ?? "release",
      environment: "production",
      approvalsRequired: r.approvalsRequired ?? 2,
      policyKeys: ["default-standard-production-release"],
      decisions: (r.decisions ?? []).map((d) => ({ ...d, auditSequence: BigInt(d.auditSequence ?? 0) })),
      ...(r.createdAt !== undefined && { createdAt: timestampFromMs(r.createdAt) }),
    });
  const refuse = () => {
    if (data.refusal !== undefined) {
      throw new ConnectError(data.refusal, Code.PermissionDenied);
    }
  };
  service(ApprovalService, {
    listApprovals: (req) => {
      fail();
      // As the server: an empty app lists the organisation's own requests only, never an app's.
      const all = (data.requests ?? []).filter((r) => r.appId === req.appId);
      return { approvals: all.filter((r) => req.status === "" || r.status === req.status).map(request) };
    },
    getApprovalReview: (req) => {
      fail();
      const found = (data.requests ?? []).find((r) => r.id === req.id);
      if (found === undefined) {
        throw new ConnectError("not found", Code.NotFound);
      }
      return {
        approval: request(found),
        diff: new TextEncoder().encode(found.diff ?? ""),
        risk: { level: found.risk ?? "low", reasons: [] },
        changelog: ["Fix the checkout total"],
        installBase: [{ channel: "stable", releaseSequence: 12n, hostBuild: "1.2.0", devices: 40n }],
        reports: (found.reports ?? []).map((r) => ({
          kind: r.kind,
          content: new TextEncoder().encode(JSON.stringify(r.content)),
        })),
      };
    },
    decideApproval: (req) => {
      refuse();
      data.decided?.push({ appId: req.appId, id: req.id, decision: req.decision, comment: req.comment });
      return {};
    },
    listPolicies: () => {
      fail();
      return {
        policies: (data.policies ?? []).map((p) => ({
          key: p.key,
          version: 1,
          document: new TextEncoder().encode(
            JSON.stringify({
              key: p.key,
              name: p.name,
              match: { resources: ["release"] },
              require: { approvers: p.approvers },
            }),
          ),
        })),
      };
    },
    putPolicy: (req) => {
      data.saved?.push(new TextDecoder().decode(req.document));
      return {};
    },
    simulatePolicy: (req) => {
      data.simulated?.push({
        document: new TextDecoder().decode(req.document),
        resource: req.change?.resource ?? "",
        environment: req.change?.environment ?? "",
      });
      return {
        matches: true,
        approvalsRequired: 3,
        requirements: [{ policyKey: "mine", draft: true, approvers: 3, roles: ["reviewer"] }],
      };
    },
  });
  service(BreakGlassService, {
    listBreakGlass: () => {
      fail();
      return {
        invocations: (data.breakGlass ?? []).map((b) => ({
          id: b.id,
          action: b.action,
          subject: b.subject,
          invokedBy: b.invokedBy,
          reviewStatus: b.reviewStatus,
          overdue: b.overdue ?? false,
          environment: "production",
        })),
      };
    },
    reviewBreakGlass: (req) => {
      refuse();
      data.reviewed?.push({ id: req.id, comment: req.comment });
      return {};
    },
  });
}

/** The FunctionAdminService RPCs of the Functions area, in memory. */
function functionsServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  data: FunctionsFixture,
) {
  const version = (f: FunctionsFixture["functions"][number]) => ({
    appId: "app1",
    name: f.name,
    version: f.version,
    placement: f.placement ?? "server",
    moduleSha256: `module-${f.name}`,
    abiVersion: 1,
    inputSchema: '{"type":"object"}',
    outputSchema: '{"type":"number"}',
    testsPassed: f.testsPassed ?? true,
    assurance: f.assurance ?? "",
    sourceId: f.sourceId ?? `src-${f.name}`,
    ...(f.capabilities !== undefined && { capabilities: f.capabilities }),
    signature: f.signed === false ? new Uint8Array() : new Uint8Array([1]),
    provenance: {
      sourceSha256: `source-${f.name}`,
      toolchain: "rust-1.90",
      builderIdentity: "builder-1",
      dependencies: [{ name: "serde", version: "1.0.0", checksum: "x" }],
    },
  });
  const fail = () => {
    if (data.failing === true) {
      throw new ConnectError("down", Code.Unavailable);
    }
  };
  service(FunctionAdminService, {
    listFunctions: () => {
      fail();
      return { functions: data.functions.map(version) };
    },
    getFunction: (req) => {
      fail();
      const found = data.functions.find((f) => f.name === req.name);
      return { latest: found === undefined ? undefined : version(found), aliases: data.aliases ?? [] };
    },
    listVersions: (req) => ({
      versions: data.functions.filter((f) => f.name === req.name).map(version),
    }),
    setAlias: (req) => {
      data.calls?.push(`${req.alias?.name}:${req.alias?.version}`);
      return { aliases: [req.alias ?? { name: "", version: 0 }] };
    },
    getMetrics: () => ({
      invocations: BigInt(data.metrics?.invocations ?? 0),
      errorsByKind: Object.fromEntries(
        Object.entries(data.metrics?.errorsByKind ?? {}).map(([k, n]) => [k, BigInt(n)]),
      ),
      latencyP95Micros: BigInt(data.metrics?.p95 ?? 0),
    }),
    listLogs: (req) => {
      data.logEnvironments?.push(req.environmentId);
      return {
        lines: (data.logs ?? [])
          .filter((l) => l.environmentId === undefined || l.environmentId === req.environmentId)
          .map(({ environmentId: _, ...l }) => ({ time: { seconds: 1n, nanos: 0 }, version: l.version ?? 1, ...l })),
      };
    },
    async *runTests(req) {
      data.testSources?.push(req.sourceId);
      const results = data.tests?.results ?? [];
      for (const r of results) {
        yield { event: { case: "result", value: r } };
      }
      yield {
        event: {
          case: "finished",
          value: {
            passed: results.filter((r) => r.passed).length,
            failed: results.filter((r) => !r.passed).length,
            diagnostics: new Uint8Array(),
          },
        },
      };
    },
  });
}

/** The Plux Test runs of an app (TST-002): runs with their results; \`failing\` makes the calls fail. */
export interface TestRunsFixture {
  runs: {
    id: string;
    label?: string;
    source?: string;
    scenarios: {
      id: string;
      name: string;
      status: string;
      durationMs?: number;
      steps?: { description: string; status: string; message?: string }[];
    }[];
  }[];
  failing?: boolean;
}

/** ListRuns and GetRun of TestRunService, in memory. */
function testRunsServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  data: TestRunsFixture,
) {
  const view = (r: TestRunsFixture["runs"][number], withResults: boolean) => {
    const count = (status: string) => r.scenarios.filter((s) => s.status === status).length;
    return {
      id: r.id,
      reportKey: r.id,
      label: r.label ?? "",
      source: r.source ?? "ci",
      passed: count("passed"),
      failed: count("failed"),
      skipped: count("skipped"),
      scenarios: withResults
        ? r.scenarios.map((s) => ({
            id: s.id,
            name: s.name,
            status: s.status,
            durationMs: BigInt(s.durationMs ?? 0),
            steps: (s.steps ?? []).map((st, index) => ({ index, message: "", ...st })),
          }))
        : [],
    };
  };
  const fail = () => {
    if (data.failing === true) {
      throw new ConnectError("unavailable", Code.Unavailable);
    }
  };
  service(TestRunService, {
    listRuns: () => {
      fail();
      return { runs: data.runs.map((r) => view(r, false)) };
    },
    getRun: (req) => {
      fail();
      const found = data.runs.find((r) => r.id === req.runId);
      if (found === undefined) {
        throw new ConnectError("not found", Code.NotFound);
      }
      return { run: view(found, true) };
    },
  });
}

/** The analytics area's fixture (STU-114, ANL-020, ANL-040). */
export interface AnalyticsFixture {
  /** Daily rollup points by event name. */
  rollups?: Record<
    string,
    { day: string; events: number; plugin?: string; page?: string; p50?: number; p90?: number; p99?: number }[]
  >;
  funnels?: { id: string; name: string; steps: string[]; counts?: number[] }[];
  errors?: {
    id: string;
    fingerprint: string;
    code: string;
    pluginKey: string;
    route: string;
    nodePath: string;
    events: number;
  }[];
  overview?: { appId: string; sessions: number; screenViews: number; errors: number; firingAlerts: number }[];
  /** Session replays of the environment (ANL-050), each with its events. */
  replays?: { id: string; route: string; durationMs: number; events: Record<string, unknown>[] }[];
  /** Calls the test can assert on. */
  calls?: { method: string; request: unknown }[];
}

function analyticsAreaServices(
  service: Parameters<Parameters<typeof createRouterTransport>[0]>[0]["service"],
  data: AnalyticsFixture,
) {
  const calls = data.calls ?? [];
  const funnels = data.funnels ?? [];
  const replays = data.replays ?? [];
  const summary = (r: (typeof replays)[number]) => ({
    id: r.id,
    appId: "app1",
    route: r.route,
    durationMs: r.durationMs,
    eventCount: r.events.length,
    startedAt: timestampFromMs(Date.parse("2026-10-28T10:00:00Z")),
  });
  service(ReplayService, {
    listReplays: () => ({ replays: replays.map(summary) }),
    getReplay: (req: GetReplayRequest) => {
      const r = replays.find((x) => x.id === req.id);
      if (r === undefined) {
        throw new ConnectError("no such replay", Code.NotFound);
      }
      return { replay: summary(r), events: r.events as never };
    },
  } as never);
  const view = (f: (typeof funnels)[number]) => ({
    id: f.id,
    appId: "app1",
    name: f.name,
    steps: f.steps,
    revision: 1n,
  });
  service(AnalyticsService, {
    ...analyticsAdmin({}),
    queryRollups: (req) => ({
      points: (data.rollups?.[req.metric] ?? []).map((r) => ({
        bucket: timestampFromMs(Date.parse(`${r.day}T00:00:00Z`)),
        group: { pluginKey: r.plugin ?? "", page: r.page ?? "" },
        events: BigInt(r.events),
        p50: r.p50 ?? 0,
        p90: r.p90 ?? 0,
        p99: r.p99 ?? 0,
      })),
    }),
    getOverview: () => ({
      apps: (data.overview ?? []).map((a) => ({
        ...a,
        sessions: BigInt(a.sessions),
        screenViews: BigInt(a.screenViews),
        errors: BigInt(a.errors),
      })),
    }),
    listFunnels: () => ({ funnels: funnels.map(view) }),
    createFunnel: (req) => {
      calls.push({ method: "createFunnel", request: { name: req.funnel?.name, steps: req.funnel?.steps } });
      const f = { id: `f${funnels.length + 1}`, name: req.funnel?.name ?? "", steps: req.funnel?.steps ?? [] };
      funnels.push(f);
      return { funnel: view(f) };
    },
    deleteFunnel: (req) => {
      calls.push({ method: "deleteFunnel", request: { id: req.id } });
      funnels.splice(
        funnels.findIndex((f) => f.id === req.id),
        1,
      );
      return {};
    },
    getFunnelResult: (req) => {
      const f = funnels.find((x) => x.id === req.id);
      if (f === undefined) {
        throw new ConnectError("no such funnel", Code.NotFound);
      }
      const counts = f.counts ?? f.steps.map(() => 0);
      return {
        funnel: view(f),
        steps: f.steps.map((event, i) => ({
          event,
          events: BigInt(counts[i] ?? 0),
          sessions: BigInt(counts[i] ?? 0),
          conversion: (counts[0] ?? 0) === 0 ? 0 : (counts[i] ?? 0) / (counts[0] ?? 1),
        })),
      };
    },
    listErrorGroups: () => ({
      groups: (data.errors ?? []).map((e) => ({
        ...e,
        appId: "app1",
        events: BigInt(e.events),
        devices: 1n,
        frames: [],
        trend: [],
      })),
    }),
    getErrorGroup: (req) => {
      const e = (data.errors ?? []).find((x) => x.id === req.id);
      if (e === undefined) {
        throw new ConnectError("no such group", Code.NotFound);
      }
      return {
        group: {
          ...e,
          appId: "app1",
          events: BigInt(e.events),
          devices: 1n,
          frames: ["root", "root/0"],
          trend: [],
          jsonPath: "$.root",
          sourceFile: "pages/home.json",
        },
        samples: [
          { eventId: "ev1", occurredAt: timestampFromMs(Date.parse("2026-10-20T10:00:00Z")), fieldsJson: "{}" },
        ],
      };
    },
  });
}
