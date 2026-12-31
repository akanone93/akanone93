// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the text channel pages (STU-139 to STU-145). */
export function ussdMessages(i18n: I18n) {
  return {
    navLabel: i18n._({
      id: "ussd.navLabel",
      message: "Text channels",
      comment: "Sidebar area for USSD.",
    }),
    navCodes: i18n._({
      id: "ussd.navCodes",
      message: "Short codes",
      comment: "Sidebar entry.",
    }),
    navConnections: i18n._({
      id: "ussd.navConnections",
      message: "Connections",
      comment: "Sidebar entry: connections to operators.",
    }),
    navSettings: i18n._({
      id: "ussd.navSettings",
      message: "Channel settings",
      comment: "Sidebar entry: an app's settings on USSD.",
    }),
    navRuntimes: i18n._({
      id: "ussd.navRuntimes",
      message: "Server runtimes",
      comment: "Sidebar entry.",
    }),
    navDecisions: i18n._({
      id: "ussd.navDecisions",
      message: "Short code approvals",
      comment: "Installation sidebar entry.",
    }),
    loading: i18n._({
      id: "ussd.loading",
      message: "Loading",
      comment: "Shown while a page loads.",
    }),
    loadFailed: i18n._({
      id: "ussd.loadFailed",
      message: "The page could not be loaded.",
      comment: "A read failed.",
    }),
    saveFailed: i18n._({
      id: "ussd.saveFailed",
      message: "The change was not saved.",
      comment: "A change was refused.",
    }),
    noPermission: i18n._({
      id: "ussd.noPermission",
      message: "You do not have the permission for this.",
      comment: "Why an action is disabled.",
    }),
    save: i18n._({
      id: "ussd.save",
      message: "Save",
      comment: "Button.",
    }),
    saved: i18n._({
      id: "ussd.saved",
      message: "Saved.",
      comment: "Status after a save.",
    }),
    cancel: i18n._({
      id: "ussd.cancel",
      message: "Cancel",
      comment: "Button.",
    }),
    remove: i18n._({
      id: "ussd.remove",
      message: "Remove",
      comment: "Button.",
    }),
    add: i18n._({
      id: "ussd.add",
      message: "Add",
      comment: "Button.",
    }),
    reload: i18n._({
      id: "ussd.reload",
      message: "Reload",
      comment: "Button that reads the data again.",
    }),
    colName: i18n._({
      id: "ussd.colName",
      message: "Name",
      comment: "Column heading.",
    }),
    colActions: i18n._({
      id: "ussd.colActions",
      message: "Actions",
      comment: "Column heading.",
    }),
    codesTitle: i18n._({
      id: "ussd.codesTitle",
      message: "Short codes",
      comment: "Page heading.",
    }),
    codesCaption: i18n._({
      id: "ussd.codesCaption",
      message: "Numbers people dial, and the proof that they are yours.",
      comment: "Page purpose.",
    }),
    codesEmpty: i18n._({
      id: "ussd.codesEmpty",
      message: "No short code is registered yet.",
      comment: "Empty list.",
    }),
    colCode: i18n._({
      id: "ussd.colCode",
      message: "Code",
      comment: "Column heading.",
    }),
    colCountry: i18n._({
      id: "ussd.colCountry",
      message: "Country",
      comment: "Column heading.",
    }),
    colState: i18n._({
      id: "ussd.colState",
      message: "State",
      comment: "Column heading.",
    }),
    colProof: i18n._({
      id: "ussd.colProof",
      message: "Proof",
      comment: "Column heading.",
    }),
    colProvider: i18n._({
      id: "ussd.colProvider",
      message: "Provider",
      comment: "Column heading.",
    }),
    register: i18n._({
      id: "ussd.register",
      message: "Register short code",
      comment: "Button.",
    }),
    codeField: i18n._({
      id: "ussd.codeField",
      message: "Code, without star and hash",
      comment: "Field label.",
    }),
    countryField: i18n._({
      id: "ussd.countryField",
      message: "Country (two letters)",
      comment: "Field label.",
    }),
    descriptionField: i18n._({
      id: "ussd.descriptionField",
      message: "Description",
      comment: "Field label.",
    }),
    stateUnproven: i18n._({
      id: "ussd.stateUnproven",
      message: "Not proven",
      comment: "Short code state.",
    }),
    stateProven: i18n._({
      id: "ussd.stateProven",
      message: "Waiting for approval",
      comment: "Short code state.",
    }),
    stateActive: i18n._({
      id: "ussd.stateActive",
      message: "Active",
      comment: "Short code state.",
    }),
    stateRefused: i18n._({
      id: "ussd.stateRefused",
      message: "Refused",
      comment: "Short code state.",
    }),
    proofDial: i18n._({
      id: "ussd.proofDial",
      message: "Verification dial",
      comment: "How ownership was proven.",
    }),
    proofOperator: i18n._({
      id: "ussd.proofOperator",
      message: "Operator confirmation",
      comment: "How ownership was proven.",
    }),
    proofNone: i18n._({
      id: "ussd.proofNone",
      message: "—",
      comment: "No proof yet.",
    }),
    startProof: i18n._({
      id: "ussd.startProof",
      message: "Prove ownership",
      comment: "Button that starts the proof.",
    }),
    dialThis: (dial: string, expires: string) =>
      i18n._({
        id: "ussd.dialThis",
        message: "Dial {dial} from a phone of this operator before {expires}. Then reload the list.",
        values: { dial, expires },
        comment: "What to dial. {dial} is a number, {expires} a time.",
      }),
    confirmOperator: i18n._({
      id: "ussd.confirmOperator",
      message: "Confirm by operator",
      comment: "Button for installation administrators.",
    }),
    reference: i18n._({
      id: "ussd.reference",
      message: "Operator reference, such as a contract number",
      comment: "Field label.",
    }),
    confirm: i18n._({
      id: "ussd.confirm",
      message: "Confirm",
      comment: "Button.",
    }),
    release: i18n._({
      id: "ussd.release",
      message: "Release",
      comment: "Button that gives a code up.",
    }),
    releaseTitle: (code: string) =>
      i18n._({
        id: "ussd.releaseTitle",
        message: "Release {code}?",
        values: { code },
        comment: "Confirm dialog title.",
      }),
    releaseBody: i18n._({
      id: "ussd.releaseBody",
      message: "The code stops opening anything and can be registered again by anyone.",
      comment: "Confirm dialog body.",
    }),
    routesLink: i18n._({
      id: "ussd.routesLink",
      message: "Routes",
      comment: "Link to what a code opens.",
    }),
    decisionNote: (note: string) =>
      i18n._({
        id: "ussd.decisionNote",
        message: "Note: {note}",
        values: { note },
        comment: "Why a code was refused.",
      }),
    switchProvider: i18n._({
      id: "ussd.switchProvider",
      message: "Switch provider",
      comment: "Button.",
    }),
    switchReason: i18n._({
      id: "ussd.switchReason",
      message: "Reason for the change",
      comment: "Field label.",
    }),
    providerNone: i18n._({
      id: "ussd.providerNone",
      message: "No provider",
      comment: "A code has no connection.",
    }),
    pendingTitle: i18n._({
      id: "ussd.pendingTitle",
      message: "Waiting for approval",
      comment: "Notice heading.",
    }),
    pendingBody: i18n._({
      id: "ussd.pendingBody",
      message: "The change takes effect once it is approved.",
      comment: "Notice text.",
    }),
    pendingOpen: i18n._({
      id: "ussd.pendingOpen",
      message: "Open the approval request",
      comment: "Link.",
    }),
    decisionsTitle: i18n._({
      id: "ussd.decisionsTitle",
      message: "Short code approvals",
      comment: "Page heading.",
    }),
    decisionsCaption: i18n._({
      id: "ussd.decisionsCaption",
      message: "Proven codes of every organisation that wait for your decision.",
      comment: "Page purpose.",
    }),
    decisionsEmpty: i18n._({
      id: "ussd.decisionsEmpty",
      message: "No short code waits for a decision.",
      comment: "Empty list.",
    }),
    colOrganisation: i18n._({
      id: "ussd.colOrganisation",
      message: "Organisation",
      comment: "Column heading.",
    }),
    approve: i18n._({
      id: "ussd.approve",
      message: "Approve",
      comment: "Button.",
    }),
    refuse: i18n._({
      id: "ussd.refuse",
      message: "Refuse",
      comment: "Button.",
    }),
    noteField: i18n._({
      id: "ussd.noteField",
      message: "Note (required to refuse)",
      comment: "Field label.",
    }),
    routesTitle: (code: string) =>
      i18n._({
        id: "ussd.routesTitle",
        message: "What {code} opens",
        values: { code },
        comment: "Page heading.",
      }),
    routesCaption: i18n._({
      id: "ussd.routesCaption",
      message: "Changes apply without a new release.",
      comment: "Page purpose.",
    }),
    routesUnknown: i18n._({
      id: "ussd.routesUnknown",
      message: "No such short code.",
      comment: "The code of the address does not exist.",
    }),
    opens: i18n._({
      id: "ussd.opens",
      message: "The code opens",
      comment: "Field label.",
    }),
    opensApp: i18n._({
      id: "ussd.opensApp",
      message: "One app",
      comment: "Choice.",
    }),
    opensMenu: i18n._({
      id: "ussd.opensMenu",
      message: "A menu of apps",
      comment: "Choice.",
    }),
    app: i18n._({
      id: "ussd.app",
      message: "App",
      comment: "Field label.",
    }),
    environment: i18n._({
      id: "ussd.environment",
      message: "Environment",
      comment: "Field label.",
    }),
    menuTitle: (language: string) =>
      i18n._({
        id: "ussd.menuTitle",
        message: "Menu title ({language})",
        values: { language },
        comment: "Field label.",
      }),
    menuLabel: (language: string) =>
      i18n._({
        id: "ussd.menuLabel",
        message: "Label ({language})",
        values: { language },
        comment: "Field label.",
      }),
    addLanguage: i18n._({
      id: "ussd.addLanguage",
      message: "Add language",
      comment: "Button.",
    }),
    languageCode: i18n._({
      id: "ussd.languageCode",
      message: "Language code, such as am",
      comment: "Field label.",
    }),
    menu: i18n._({
      id: "ussd.menu",
      message: "Menu entries",
      comment: "Section heading.",
    }),
    addEntry: i18n._({
      id: "ussd.addEntry",
      message: "Add app to menu",
      comment: "Button.",
    }),
    hidden: i18n._({
      id: "ussd.hidden",
      message: "Hidden",
      comment: "Checkbox label.",
    }),
    moveUp: (position: string) =>
      i18n._({
        id: "ussd.moveUp",
        message: "Move entry {position} up",
        values: { position },
        comment: "Button name.",
      }),
    moveDown: (position: string) =>
      i18n._({
        id: "ussd.moveDown",
        message: "Move entry {position} down",
        values: { position },
        comment: "Button name.",
      }),
    dragEntry: (position: string) =>
      i18n._({
        id: "ussd.dragEntry",
        message: "Drag to reorder entry {position}",
        values: { position },
        comment: "Drag handle name.",
      }),
    entry: (position: string) =>
      i18n._({
        id: "ussd.entry",
        message: "Entry {position}",
        values: { position },
        comment: "Group name of a menu entry.",
      }),
    preview: i18n._({
      id: "ussd.preview",
      message: "Preview",
      comment: "Heading of the menu preview.",
    }),
    previewApp: (app: string) =>
      i18n._({
        id: "ussd.previewApp",
        message: "The code opens {app} directly.",
        values: { app },
        comment: "Preview of a direct app.",
      }),
    subCodes: i18n._({
      id: "ussd.subCodes",
      message: "Sub-codes",
      comment: "Section heading.",
    }),
    subCode: i18n._({
      id: "ussd.subCode",
      message: "Digits, such as 2*5",
      comment: "Field label.",
    }),
    plugin: i18n._({
      id: "ussd.plugin",
      message: "Plugin key",
      comment: "Field label.",
    }),
    page: i18n._({
      id: "ussd.page",
      message: "Page route",
      comment: "Field label.",
    }),
    addSubCode: i18n._({
      id: "ussd.addSubCode",
      message: "Add sub-code",
      comment: "Button.",
    }),
    entryBlocked: (reason: string) =>
      i18n._({
        id: "ussd.entryBlocked",
        message: "This entry is blocked: {reason}",
        values: { reason },
        comment: "Why the server refuses a menu entry.",
      }),
    conflict: i18n._({
      id: "ussd.conflict",
      message: "Someone else changed the routes. Reload to see them.",
      comment: "Version conflict.",
    }),
    settingsTitle: i18n._({
      id: "ussd.settingsTitle",
      message: "Channel settings",
      comment: "Page heading.",
    }),
    settingsCaption: i18n._({
      id: "ussd.settingsCaption",
      message: "Settings of an app on USSD, per environment.",
      comment: "Page purpose.",
    }),
    smsTitle: i18n._({ id: "ussd.smsTitle", message: "SMS", comment: "Section heading." }),
    smsConnection: i18n._({
      id: "ussd.smsConnection",
      message: "Connection that sends",
      comment: "Field: the operator connection an app sends SMS through.",
    }),
    smsNoConnection: i18n._({
      id: "ussd.smsNoConnection",
      message: "None: the app sends no SMS",
      comment: "Option.",
    }),
    smsSender: i18n._({ id: "ussd.smsSender", message: "Sender", comment: "Field." }),
    smsSenderHelp: i18n._({
      id: "ussd.smsSenderHelp",
      message: "A number, or a name of at most 11 characters.",
      comment: "Field help.",
    }),
    smsFromDevices: i18n._({
      id: "ussd.smsFromDevices",
      message: "Let phones send",
      comment: "Switch: the app on a phone may send the templates of its plugins by SMS.",
    }),
    saveSms: i18n._({ id: "ussd.saveSms", message: "Save SMS settings", comment: "Button." }),
    noApps: i18n._({
      id: "ussd.noApps",
      message: "There is no app yet.",
      comment: "Empty state.",
    }),
    paused: i18n._({
      id: "ussd.paused",
      message: "Pause USSD for this app",
      comment: "Checkbox label.",
    }),
    pausedMessage: (language: string) =>
      i18n._({
        id: "ussd.pausedMessage",
        message: "Message while paused ({language})",
        values: { language },
        comment: "Field label.",
      }),
    connectionsTitle: i18n._({
      id: "ussd.connectionsTitle",
      message: "Connections",
      comment: "Page heading.",
    }),
    connectionsCaption: i18n._({
      id: "ussd.connectionsCaption",
      message: "Connections to operators and providers.",
      comment: "Page purpose.",
    }),
    connectionsEmpty: i18n._({
      id: "ussd.connectionsEmpty",
      message: "No connection is configured yet.",
      comment: "Empty list.",
    }),
    colProfile: i18n._({
      id: "ussd.colProfile",
      message: "Profile",
      comment: "Column heading.",
    }),
    colHealth: i18n._({
      id: "ussd.colHealth",
      message: "Health",
      comment: "Column heading.",
    }),
    ready: i18n._({
      id: "ussd.ready",
      message: "Ready",
      comment: "Connection health.",
    }),
    notReady: (problem: string) =>
      i18n._({
        id: "ussd.notReady",
        message: "Not ready: {problem}",
        values: { problem },
        comment: "Connection health.",
      }),
    disabled: i18n._({
      id: "ussd.disabled",
      message: "Disabled",
      comment: "Connection health.",
    }),
    newConnection: i18n._({
      id: "ussd.newConnection",
      message: "New connection",
      comment: "Section heading.",
    }),
    editConnection: (name: string) =>
      i18n._({
        id: "ussd.editConnection",
        message: "Edit {name}",
        values: { name },
        comment: "Section heading.",
      }),
    edit: i18n._({
      id: "ussd.edit",
      message: "Edit",
      comment: "Button.",
    }),
    delete: i18n._({
      id: "ussd.delete",
      message: "Delete",
      comment: "Button.",
    }),
    deleteTitle: (name: string) =>
      i18n._({
        id: "ussd.deleteTitle",
        message: "Delete {name}?",
        values: { name },
        comment: "Confirm dialog title.",
      }),
    deleteBody: i18n._({
      id: "ussd.deleteBody",
      message: "The connection and its secrets are removed.",
      comment: "Confirm dialog body.",
    }),
    profile: i18n._({
      id: "ussd.profile",
      message: "Provider profile",
      comment: "Field label.",
    }),
    connectionName: i18n._({
      id: "ussd.connectionName",
      message: "Connection name",
      comment: "Field label.",
    }),
    networks: i18n._({
      id: "ussd.networks",
      message: "Allowed networks (comma separated)",
      comment: "Field label.",
    }),
    region: i18n._({
      id: "ussd.region",
      message: "Region of the endpoint (country code)",
      comment: "Field label.",
    }),
    enabled: i18n._({
      id: "ussd.enabled",
      message: "Enabled",
      comment: "Checkbox label.",
    }),
    secretSet: i18n._({
      id: "ussd.secretSet",
      message: "Set. Type a new value to replace it.",
      comment: "A stored secret is never shown.",
    }),
    create: i18n._({
      id: "ussd.create",
      message: "Create connection",
      comment: "Button.",
    }),
    callbackTitle: i18n._({
      id: "ussd.callbackTitle",
      message: "Callback path",
      comment: "Heading; shown once after creation.",
    }),
    callbackNote: i18n._({
      id: "ussd.callbackNote",
      message: "Give this path to the provider. It is shown only now.",
      comment: "Note under the path.",
    }),
    dismiss: i18n._({
      id: "ussd.dismiss",
      message: "Dismiss",
      comment: "Button.",
    }),
    residency: i18n._({
      id: "ussd.residency",
      message: "This endpoint is outside the installation's data-residency region (PLX-6312).",
      comment: "Non-blocking warning.",
    }),
    runtimesTitle: i18n._({
      id: "ussd.runtimesTitle",
      message: "Server runtimes",
      comment: "Page heading.",
    }),
    runtimesCaption: i18n._({
      id: "ussd.runtimesCaption",
      message: "The ussd deployments that serve your apps. Each change asks for your security key.",
      comment: "Page purpose.",
    }),
    runtimesEmpty: i18n._({
      id: "ussd.runtimesEmpty",
      message: "No runtime is enrolled yet.",
      comment: "Empty list.",
    }),
    colStatus: i18n._({
      id: "ussd.colStatus",
      message: "Status",
      comment: "Column heading.",
    }),
    colLastSeen: i18n._({
      id: "ussd.colLastSeen",
      message: "Last seen",
      comment: "Column heading.",
    }),
    never: i18n._({
      id: "ussd.never",
      message: "Never",
      comment: "No time recorded.",
    }),
    active: i18n._({
      id: "ussd.active",
      message: "Active",
      comment: "Runtime status.",
    }),
    revoked: i18n._({
      id: "ussd.revoked",
      message: "Revoked",
      comment: "Runtime status.",
    }),
    details: i18n._({
      id: "ussd.details",
      message: "Details",
      comment: "Button.",
    }),
    enrol: i18n._({
      id: "ussd.enrol",
      message: "Enrol runtime",
      comment: "Button.",
    }),
    enrolRequest: i18n._({
      id: "ussd.enrolRequest",
      message: "Enrolment request printed by the ussd role",
      comment: "Field label.",
    }),
    runtimeName: i18n._({
      id: "ussd.runtimeName",
      message: "Name (lower-case letters, digits, hyphens)",
      comment: "Field label.",
    }),
    workload: i18n._({
      id: "ussd.workload",
      message: "Workload identity (optional)",
      comment: "Field label.",
    }),
    scopes: i18n._({
      id: "ussd.scopes",
      message: "Apps it may serve",
      comment: "Section heading.",
    }),
    saveScopes: i18n._({
      id: "ussd.saveScopes",
      message: "Save apps",
      comment: "Button.",
    }),
    keys: i18n._({
      id: "ussd.keys",
      message: "Key generations",
      comment: "Section heading.",
    }),
    generation: i18n._({
      id: "ussd.generation",
      message: "Generation",
      comment: "Column heading.",
    }),
    thumbprint: i18n._({
      id: "ussd.thumbprint",
      message: "Proof key thumbprint",
      comment: "Column heading.",
    }),
    backend: i18n._({
      id: "ussd.backend",
      message: "Key store",
      comment: "Column heading.",
    }),
    created: i18n._({
      id: "ussd.created",
      message: "Created",
      comment: "Column heading.",
    }),
    retired: i18n._({
      id: "ussd.retired",
      message: "Retired",
      comment: "Column heading.",
    }),
    rotate: i18n._({
      id: "ussd.rotate",
      message: "Rotate keys",
      comment: "Button.",
    }),
    rotateRequest: i18n._({
      id: "ussd.rotateRequest",
      message: "New enrolment request",
      comment: "Field label.",
    }),
    revoke: i18n._({
      id: "ussd.revoke",
      message: "Revoke runtime",
      comment: "Button.",
    }),
    revokeReason: i18n._({
      id: "ussd.revokeReason",
      message: "Reason for revoking",
      comment: "Field label.",
    }),
    revokeTitle: (name: string) =>
      i18n._({
        id: "ussd.revokeTitle",
        message: "Revoke {name}?",
        values: { name },
        comment: "Confirm dialog title.",
      }),
    revokeBody: (name: string) =>
      i18n._({
        id: "ussd.revokeBody",
        message: "{name} stops serving its apps at once. Sessions on it end. This cannot be undone.",
        values: { name },
        comment: "Confirm dialog body, naming the effect.",
      }),
    revokedReason: (reason: string) =>
      i18n._({
        id: "ussd.revokedReason",
        message: "Revoked: {reason}",
        values: { reason },
        comment: "Why it was revoked.",
      }),
    navExceptions: i18n._({
      id: "ussd.navExceptions",
      message: "Exceptions",
      comment: "Sidebar entry: USSD security exceptions.",
    }),
    exceptionsTitle: i18n._({ id: "ussd.exceptionsTitle", message: "USSD exceptions", comment: "Page title." }),
    exceptionsCaption: i18n._({
      id: "ussd.exceptionsCaption",
      message: "Where an app under the maximum profile may still act on USSD, and on which checks.",
      comment: "Page description.",
    }),
    exceptionWarningTitle: i18n._({
      id: "ussd.exceptionWarningTitle",
      message: "An exception lowers the security profile",
      comment: "Warning title.",
    }),
    exceptionWarningBody: i18n._({
      id: "ussd.exceptionWarningBody",
      message:
        "USSD cannot prove the device. An operator can read a PIN typed on it, and a swapped SIM receives the session. Request an exception only for what needs it; another person must approve it, and it is audited.",
      comment: "Warning text.",
    }),
    exceptionsEmpty: i18n._({
      id: "ussd.exceptionsEmpty",
      message: "No exception has been requested for this app and environment.",
      comment: "Empty list.",
    }),
    colFactors: i18n._({ id: "ussd.colFactors", message: "Factors", comment: "Table column." }),
    colGuards: i18n._({ id: "ussd.colGuards", message: "Guards", comment: "Table column." }),
    colExpires: i18n._({ id: "ussd.colExpires", message: "Expires", comment: "Table column." }),
    colApproval: i18n._({ id: "ussd.colApproval", message: "Approval", comment: "Table column." }),
    wholeApp: i18n._({ id: "ussd.wholeApp", message: "The whole app", comment: "Exception without guards." }),
    factorSim: i18n._({
      id: "ussd.factorSim",
      message: "Operator number with SIM-swap check",
      comment: "Factor name.",
    }),
    factorPin: i18n._({ id: "ussd.factorPin", message: "PIN verified by the institution", comment: "Factor name." }),
    factorInapp: i18n._({ id: "ussd.factorInapp", message: "Approval in the registered app", comment: "Factor name." }),
    stateRequested: i18n._({ id: "ussd.stateRequested", message: "Waits for approval", comment: "Exception state." }),
    stateInForce: i18n._({ id: "ussd.stateInForce", message: "In force", comment: "Exception state." }),
    stateRevoked: i18n._({ id: "ussd.stateRevoked", message: "Revoked", comment: "Exception state." }),
    stateExpired: i18n._({ id: "ussd.stateExpired", message: "Expired", comment: "Exception state." }),
    exceptionRevokeReason: i18n._({
      id: "ussd.exceptionRevokeReason",
      message: "Why it is revoked",
      comment: "Field.",
    }),
    revokeException: i18n._({
      id: "ussd.revokeException",
      message: "Revoke exception",
      comment: "Button that confirms.",
    }),
    requestTitle: i18n._({ id: "ussd.requestTitle", message: "Request an exception", comment: "Form heading." }),
    factorsGroup: i18n._({
      id: "ussd.factorsGroup",
      message: "Factors a session must have",
      comment: "Checkbox group.",
    }),
    unknownSwap: i18n._({ id: "ussd.unknownSwap", message: "Accept an unknown SIM-swap answer", comment: "Checkbox." }),
    guards: i18n._({
      id: "ussd.guards",
      message: "Guards, separated by commas (empty for the whole app)",
      comment: "Field.",
    }),
    reason: i18n._({ id: "ussd.reason", message: "Reason", comment: "Field." }),
    endDate: i18n._({ id: "ussd.endDate", message: "End date", comment: "Field." }),
    request: i18n._({ id: "ussd.request", message: "Request exception", comment: "Button." }),
    exceptionRevoke: i18n._({ id: "ussd.exceptionRevoke", message: "Revoke", comment: "Button." }),
    navDelegates: i18n._({
      id: "ussd.navDelegates",
      message: "Delegates",
      comment: "Sidebar entry: auth and storage delegates.",
    }),
    delegatesTitle: i18n._({
      id: "ussd.delegatesTitle",
      message: "Auth and storage delegates",
      comment: "Page title.",
    }),
    delegatesCaption: i18n._({
      id: "ussd.delegatesCaption",
      message: "The institution's services that verify a PIN and keep user data for USSD sessions.",
      comment: "Page description.",
    }),
    authDelegate: i18n._({ id: "ussd.authDelegate", message: "Auth delegate", comment: "Section heading." }),
    storageDelegate: i18n._({ id: "ussd.storageDelegate", message: "Storage delegate", comment: "Section heading." }),
    notConfigured: i18n._({ id: "ussd.notConfigured", message: "Not configured yet.", comment: "Note." }),
    transport: i18n._({ id: "ussd.transport", message: "Called as", comment: "Field." }),
    transportHttps: i18n._({ id: "ussd.transportHttps", message: "HTTPS endpoint", comment: "Choice." }),
    transportFunction: i18n._({ id: "ussd.transportFunction", message: "Plux Function", comment: "Choice." }),
    endpoint: i18n._({ id: "ussd.endpoint", message: "Endpoint", comment: "Field." }),
    functionName: i18n._({ id: "ussd.functionName", message: "Function", comment: "Field." }),
    serverRoots: i18n._({
      id: "ussd.serverRoots",
      message: "Server root certificates (PEM, empty for the public ones)",
      comment: "Field.",
    }),
    clientCertificate: i18n._({ id: "ussd.clientCertificate", message: "Client certificate (PEM)", comment: "Field." }),
    clientKey: i18n._({ id: "ussd.clientKey", message: "Client private key (PEM)", comment: "Field." }),
    clientKeyKept: i18n._({
      id: "ussd.clientKeyKept",
      message: "A key is stored and is never shown. Leave empty to keep it.",
      comment: "Field help.",
    }),
    clientKeyWrite: i18n._({
      id: "ussd.clientKeyWrite",
      message: "Written only: it is never shown again.",
      comment: "Field help.",
    }),
    delegateRegion: i18n._({
      id: "ussd.delegateRegion",
      message: "Region of the endpoint (two letters)",
      comment: "Field.",
    }),
    delegatePrivate: i18n._({
      id: "ussd.delegatePrivate",
      message: "Allow private and loopback addresses",
      comment: "Switch that lets a delegate stand at a private network address.",
    }),
    delegatePrivateWarning: i18n._({
      id: "ussd.delegatePrivateWarning",
      message:
        "Unsafe: sessions could then reach the server's own network. Leave it off unless the institution is reached over a private network.",
      comment: "Warning beside the switch that allows private addresses.",
    }),
    saveDelegate: i18n._({ id: "ussd.saveDelegate", message: "Save delegate", comment: "Button." }),
    removeDelegate: i18n._({ id: "ussd.removeDelegate", message: "Remove delegate", comment: "Button." }),
    removeDelegateBody: i18n._({
      id: "ussd.removeDelegateBody",
      message: "USSD sessions that need it fail until another is configured.",
      comment: "Dialog text.",
    }),
    keysTitle: i18n._({ id: "ussd.keysTitle", message: "Institution keys", comment: "Heading." }),
    keysEmpty: i18n._({
      id: "ussd.keysEmpty",
      message: "No key yet. A delegate in service needs a PIN key.",
      comment: "Empty list.",
    }),
    colUse: i18n._({ id: "ussd.colUse", message: "Use", comment: "Table column." }),
    colKeyId: i18n._({ id: "ussd.colKeyId", message: "Key name", comment: "Table column." }),
    colFrom: i18n._({ id: "ussd.colFrom", message: "Valid from", comment: "Table column." }),
    colRetired: i18n._({ id: "ussd.colRetired", message: "Retired", comment: "Table column." }),
    usePin: i18n._({ id: "ussd.usePin", message: "PIN", comment: "Key use." }),
    useApproval: i18n._({ id: "ussd.useApproval", message: "Approval", comment: "Key use." }),
    retire: i18n._({ id: "ussd.retire", message: "Retire", comment: "Button." }),
    retireBody: i18n._({
      id: "ussd.retireBody",
      message: "New PINs and approvals stop using this key at once. This cannot be undone.",
      comment: "Dialog text.",
    }),
    publicKey: i18n._({
      id: "ussd.publicKey",
      message: "Public key (base64 of the uncompressed P-256 point)",
      comment: "Field.",
    }),
    badKey: i18n._({ id: "ussd.badKey", message: "This is not base64.", comment: "Field error." }),
    addKey: i18n._({ id: "ussd.addKey", message: "Add key", comment: "Button." }),
    testTitle: i18n._({ id: "ussd.testTitle", message: "Test call", comment: "Heading." }),
    testNote: i18n._({
      id: "ussd.testNote",
      message: "The test calls the auth delegate without a real PIN. Never type a PIN here.",
      comment: "Statement.",
    }),
    testNumber: i18n._({ id: "ussd.testNumber", message: "Phone number to test with", comment: "Field." }),
    runTest: i18n._({ id: "ussd.runTest", message: "Run test", comment: "Button." }),
    testPassed: i18n._({ id: "ussd.testPassed", message: "The delegate answered as expected.", comment: "Result." }),
    testFailed: i18n._({ id: "ussd.testFailed", message: "The delegate failed the test.", comment: "Result." }),
    retireKey: (name: string) =>
      i18n._({ id: "ussd.retireKey", message: "Retire key {name}?", values: { name }, comment: "Dialog title." }),
    navUserData: i18n._({ id: "ussd.navUserData", message: "User-data store", comment: "Sidebar entry." }),
    userDataTitle: i18n._({ id: "ussd.userDataTitle", message: "User-data store", comment: "Page title." }),
    userDataCaption: i18n._({
      id: "ussd.userDataCaption",
      message: "Where an app keeps what plugins store for people on text channels, which have no device storage.",
      comment: "Page description.",
    }),
    modePlux: i18n._({
      id: "ussd.modePlux",
      message: "Hosted by Plux: the data is kept by the Plux server, per app and person, and needs nothing from you.",
      comment: "Explanation of a mode.",
    }),
    modeInstitution: i18n._({
      id: "ussd.modeInstitution",
      message:
        "Held by the institution: every read and write goes to your storage delegate, which must be configured under Delegates.",
      comment: "Explanation of a mode.",
    }),
    switchWarningTitle: i18n._({
      id: "ussd.switchWarningTitle",
      message: "Switching moves no data",
      comment: "Warning title.",
    }),
    switchWarningBody: i18n._({
      id: "ussd.switchWarningBody",
      message:
        "What was stored in one mode is not there in the other. People start afresh, and the old data stays where it is.",
      comment: "Warning text.",
    }),
    userDataOff: i18n._({
      id: "ussd.userDataOff",
      message: "USSD is not turned on for this app. Turn it on in the app's settings first.",
      comment: "Note.",
    }),
    storageUsers: i18n._({ id: "ussd.storageUsers", message: "Plugins that use device storage", comment: "Heading." }),
    storageUsersNone: i18n._({
      id: "ussd.storageUsersNone",
      message: "No plugin uses device storage, so the choice changes nothing yet.",
      comment: "Note.",
    }),
    navSessions: i18n._({ id: "ussd.navSessions", message: "Text sessions", comment: "Sidebar entry." }),
    sessionsTitle: i18n._({ id: "ussd.sessionsTitle", message: "Text sessions", comment: "Page title." }),
    sessionsCaption: i18n._({
      id: "ussd.sessionsCaption",
      message: "Usage, where people drop off, and what test numbers do.",
      comment: "Page description.",
    }),
    usageTitle: i18n._({ id: "ussd.usageTitle", message: "Usage, last 30 days", comment: "Heading." }),
    usageEmpty: i18n._({
      id: "ussd.usageEmpty",
      message: "Nothing was metered in this period.",
      comment: "Empty list.",
    }),
    colDay: i18n._({ id: "ussd.colDay", message: "Day", comment: "Table column." }),
    colChannel: i18n._({ id: "ussd.colChannel", message: "Channel", comment: "Table column." }),
    colSessions: i18n._({ id: "ussd.colSessions", message: "Sessions", comment: "Table column." }),
    colScreens: i18n._({ id: "ussd.colScreens", message: "Screens", comment: "Table column." }),
    colPushes: i18n._({ id: "ussd.colPushes", message: "Pushes", comment: "Table column." }),
    colSms: i18n._({ id: "ussd.colSms", message: "SMS segments", comment: "Table column." }),
    dropOffTitle: i18n._({ id: "ussd.dropOffTitle", message: "Drop-off by screen", comment: "Heading." }),
    dropOffNone: i18n._({
      id: "ussd.dropOffNone",
      message: "This app has no funnel. Create one under Analytics, with screens as its steps.",
      comment: "Empty state.",
    }),
    funnel: i18n._({ id: "ussd.funnel", message: "Funnel", comment: "Field." }),
    channelFilter: i18n._({ id: "ussd.channelFilter", message: "Sessions counted", comment: "Field." }),
    channelUssd: i18n._({ id: "ussd.channelUssd", message: "USSD only", comment: "Choice." }),
    channelAll: i18n._({ id: "ussd.channelAll", message: "All channels", comment: "Choice." }),
    colStep: i18n._({ id: "ussd.colStep", message: "Screen or event", comment: "Table column." }),
    colReached: i18n._({ id: "ussd.colReached", message: "Sessions reached", comment: "Table column." }),
    colConversion: i18n._({ id: "ussd.colConversion", message: "Of the first step", comment: "Table column." }),
    testNumbersTitle: i18n._({ id: "ussd.testNumbersTitle", message: "Test numbers", comment: "Heading." }),
    testNumbersNote: i18n._({
      id: "ussd.testNumbersNote",
      message: "Sessions from these numbers stream here with the same redaction as device sessions.",
      comment: "Statement.",
    }),
    testNumbersEmpty: i18n._({
      id: "ussd.testNumbersEmpty",
      message: "No test number is allowed.",
      comment: "Empty list.",
    }),
    colLabel: i18n._({ id: "ussd.colLabel", message: "Label", comment: "Table column." }),
    numberLabel: i18n._({ id: "ussd.numberLabel", message: "Label for the number", comment: "Field." }),
    newNumber: i18n._({ id: "ussd.newNumber", message: "Phone number", comment: "Field." }),
    hours: i18n._({ id: "ussd.hours", message: "Allowed for (hours)", comment: "Field." }),
    addNumber: i18n._({ id: "ussd.addNumber", message: "Allow number", comment: "Button." }),
    eventsTitle: i18n._({ id: "ussd.eventsTitle", message: "Events from test sessions", comment: "Heading." }),
    eventsEmpty: i18n._({
      id: "ussd.eventsEmpty",
      message: "No event yet. Dial from a test number.",
      comment: "Empty list.",
    }),
    colTime: i18n._({ id: "ussd.colTime", message: "Time", comment: "Table column." }),
    colKind: i18n._({ id: "ussd.colKind", message: "Kind", comment: "Table column." }),
    colDetail: i18n._({ id: "ussd.colDetail", message: "Detail", comment: "Table column." }),
    debugNeeded: i18n._({
      id: "ussd.debugNeeded",
      message: "Test numbers and their sessions need the permission to debug USSD.",
      comment: "Note.",
    }),
    navPush: i18n._({ id: "ussd.navPush", message: "Push", comment: "Sidebar entry: network-initiated USSD." }),
    pushTitle: i18n._({ id: "ussd.pushTitle", message: "USSD push", comment: "Page title." }),
    pushCaption: i18n._({
      id: "ussd.pushCaption",
      message: "What an app may start on a person's phone. Every use is off until someone else approves it.",
      comment: "Page description.",
    }),
    useConfirmation: i18n._({
      id: "ussd.useConfirmation",
      message: "Confirm an action the person has just started",
      comment: "Switch.",
    }),
    useServerPrompt: i18n._({
      id: "ussd.useServerPrompt",
      message: "Prompts started by the app's server",
      comment: "Switch.",
    }),
    usePinInPush: i18n._({ id: "ussd.usePinInPush", message: "Ask for the PIN inside a push", comment: "Switch." }),
    registeredName: i18n._({
      id: "ussd.registeredName",
      message: "Registered name, shown first on every pushed screen",
      comment: "Field.",
    }),
    quietStart: i18n._({ id: "ussd.quietStart", message: "Quiet hours begin", comment: "Field." }),
    quietEnd: i18n._({ id: "ussd.quietEnd", message: "Quiet hours end", comment: "Field." }),
    timeZone: i18n._({ id: "ussd.timeZone", message: "Time zone (IANA name)", comment: "Field." }),
    pushRulesTitle: i18n._({ id: "ussd.pushRulesTitle", message: "Rules in force", comment: "Heading." }),
    ruleConsent: i18n._({
      id: "ussd.ruleConsent",
      message: "A push goes only to a person who has agreed to pushes.",
      comment: "Rule.",
    }),
    ruleQuiet: i18n._({ id: "ussd.ruleQuiet", message: "Nothing is pushed during quiet hours.", comment: "Rule." }),
    rulePin: i18n._({
      id: "ussd.rulePin",
      message:
        "A PIN is asked only within the window the security setting ussdPushPinWindowSeconds allows after an action the person started.",
      comment: "Rule.",
    }),
    ruleAudit: i18n._({ id: "ussd.ruleAudit", message: "Every push is audited.", comment: "Rule." }),
    approvalNote: i18n._({
      id: "ussd.approvalNote",
      message:
        "Switching a use on, or changing the name or quiet hours while one is on, waits for another person's approval. Save again after it is given. Switching off applies at once.",
      comment: "Note.",
    }),
    ruleLimit: (count: string) =>
      i18n._({
        id: "ussd.ruleLimit",
        message:
          "One number receives at most {count, plural, one {# push} other {# pushes}} a day from an app (the installation's default).",
        values: { count },
        comment: "Rule.",
      }),
    eventsStopped: i18n._({
      id: "ussd.eventsStopped",
      message: "The events stopped.",
      comment: "Failure of the live event list.",
    }),
  };
}
