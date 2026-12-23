// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the Experiments and flags area (STU-103, ABT-001, ABT-003). */
export function experimentsMessages(i18n: I18n) {
  return {
    areaNav: i18n._({
      id: "experiments.areaNav",
      message: "Pages of the experiments area",
      comment: "Accessible name of the tabs between the experiments pages.",
    }),
    listTitle: i18n._({
      id: "experiments.listTitle",
      message: "Experiments",
      comment: "Heading of the experiments list.",
    }),
    listCaption: i18n._({
      id: "experiments.listCaption",
      message: "Experiments of this environment, with their state and the share of subjects they reach.",
      comment: "Caption under the experiments heading.",
    }),
    newLink: i18n._({
      id: "experiments.newLink",
      message: "New experiment",
      comment: "Link and heading of the experiment wizard.",
    }),
    flagsLink: i18n._({
      id: "experiments.flagsLink",
      message: "Feature flags",
      comment: "Link to and heading of the flags page.",
    }),
    statusLabel: i18n._({
      id: "experiments.statusLabel",
      message: "State",
      comment: "Label of the state filter and a column heading.",
    }),
    anyState: i18n._({
      id: "experiments.anyState",
      message: "Any state",
      comment: "Filter option: every experiment state.",
    }),
    colKey: i18n._({ id: "experiments.colKey", message: "Key", comment: "Column heading." }),
    colStarted: i18n._({ id: "experiments.colStarted", message: "Started", comment: "Column heading." }),
    colWinner: i18n._({ id: "experiments.colWinner", message: "Winner", comment: "Column heading." }),
    noExperiments: i18n._({
      id: "experiments.noExperiments",
      message: "No experiments yet.",
      comment: "Shown when no experiment matches.",
    }),
    never: i18n._({ id: "experiments.never", message: "never", comment: "Shown for a missing date." }),
    loading: i18n._({ id: "experiments.loading", message: "Loading", comment: "Shown while a page loads." }),
    loadFailed: i18n._({
      id: "experiments.loadFailed",
      message: "This could not be loaded.",
      comment: "Shown when a request fails.",
    }),
    actionFailed: i18n._({
      id: "experiments.actionFailed",
      message: "The action failed. Nothing was changed.",
      comment: "Shown when an action fails.",
    }),
    startAwaitsApproval: i18n._({
      id: "experiments.startAwaitsApproval",
      message: "The start needs approval. A request was opened in Approvals; start again once it is approved.",
      comment: "Shown when an approval policy holds the start of an experiment (for example one on a money flow).",
    }),
    authorFailed: i18n._({
      id: "experiments.authorFailed",
      message: "The experiment is registered, but its document and variants could not be written to the draft.",
      comment: "Shown when the wizard registered an experiment but could not write its project files.",
    }),
    stateDraft: i18n._({ id: "experiments.stateDraft", message: "Draft", comment: "State of an experiment." }),
    stateRunning: i18n._({ id: "experiments.stateRunning", message: "Running", comment: "State of an experiment." }),
    stateStopped: i18n._({ id: "experiments.stateStopped", message: "Stopped", comment: "State of an experiment." }),
    stateConcluded: i18n._({
      id: "experiments.stateConcluded",
      message: "Concluded",
      comment: "State of an experiment.",
    }),
    wizardTitle: i18n._({
      id: "experiments.wizardTitle",
      message: "New experiment",
      comment: "Heading of the experiment wizard.",
    }),
    wizardCaption: i18n._({
      id: "experiments.wizardCaption",
      message: "Vary a selection of the canvas, split the audience and name the metrics that decide.",
      comment: "Caption of the wizard.",
    }),
    stepTarget: i18n._({ id: "experiments.stepTarget", message: "Target", comment: "Wizard step." }),
    stepVariants: i18n._({ id: "experiments.stepVariants", message: "Variants", comment: "Wizard step and heading." }),
    stepAllocation: i18n._({ id: "experiments.stepAllocation", message: "Allocation", comment: "Wizard step." }),
    stepTargeting: i18n._({ id: "experiments.stepTargeting", message: "Targeting", comment: "Wizard step." }),
    stepMetrics: i18n._({ id: "experiments.stepMetrics", message: "Metrics", comment: "Wizard step." }),
    stepSchedule: i18n._({ id: "experiments.stepSchedule", message: "Schedule", comment: "Wizard step." }),
    back: i18n._({ id: "experiments.back", message: "Back", comment: "Button: previous wizard step." }),
    next: i18n._({ id: "experiments.next", message: "Next", comment: "Button: next wizard step." }),
    create: i18n._({
      id: "experiments.create",
      message: "Create experiment",
      comment: "Button that creates the experiment.",
    }),
    keyLabel: i18n._({ id: "experiments.keyLabel", message: "Experiment key", comment: "Label of the key field." }),
    targetLabel: i18n._({
      id: "experiments.targetLabel",
      message: "Subject of the experiment",
      comment: "Label of the field that names the varied nodes, page or prop.",
    }),
    scopeLabel: i18n._({ id: "experiments.scopeLabel", message: "Scope", comment: "Label of the scope select." }),
    scopePage: i18n._({ id: "experiments.scopePage", message: "Page", comment: "Scope option." }),
    scopeSubtree: i18n._({ id: "experiments.scopeSubtree", message: "Component subtree", comment: "Scope option." }),
    scopeProp: i18n._({ id: "experiments.scopeProp", message: "Prop value", comment: "Scope option." }),
    scopeFlow: i18n._({ id: "experiments.scopeFlow", message: "Flow", comment: "Scope option." }),
    scopePluginVersion: i18n._({
      id: "experiments.scopePluginVersion",
      message: "Plugin version",
      comment: "Scope option.",
    }),
    variantName: i18n._({
      id: "experiments.variantName",
      message: "Variant name",
      comment: "Label of a variant name field.",
    }),
    variantControl: i18n._({
      id: "experiments.variantControl",
      message: "Control",
      comment: "Marks the control variant.",
    }),
    addVariant: i18n._({
      id: "experiments.addVariant",
      message: "Add variant",
      comment: "Button that adds a variant.",
    }),
    removeVariant: i18n._({
      id: "experiments.removeVariant",
      message: "Remove variant",
      comment: "Button that removes a variant.",
    }),
    variantValue: (prop: string) =>
      i18n._({
        id: "experiments.variantValue",
        message: "Value of {prop}",
        comment: "Label of the field that gives a variant's value of the property a prop experiment varies.",
        values: { prop },
      }),
    layerLabel: i18n._({
      id: "experiments.layerLabel",
      message: "Layer",
      comment: "Label of the field naming the layer an experiment shares with others (ABT-004).",
    }),
    layerHelp: i18n._({
      id: "experiments.layerHelp",
      message:
        "Experiments in one layer are mutually exclusive: a device takes part in at most one of them. Leave empty for none.",
      comment: "Help under the layer field.",
    }),
    invalidValues: (type: string) =>
      i18n._({
        id: "experiments.invalidValues",
        message: "Each variant needs a value of the property's type ({type}).",
        comment:
          "Shown when a prop experiment's variant has no valid value. {type} is the property's type, such as int.",
        values: { type },
      }),
    invalidLayer: i18n._({
      id: "experiments.invalidLayer",
      message: "A layer name starts with a lower-case letter and has only letters and digits.",
      comment: "Shown when the layer is not a valid name.",
    }),
    invalidKey: i18n._({
      id: "experiments.invalidKey",
      message: "An experiment key starts with a lower-case letter and has only letters and digits.",
      comment: "Shown when the experiment key is not a valid name.",
    }),
    weightLabel: i18n._({
      id: "experiments.weightLabel",
      message: "Share in percent",
      comment: "Label of a variant weight field.",
    }),
    weightsSum: i18n._({
      id: "experiments.weightsSum",
      message: "The shares must add up to 100.",
      comment: "Error: variant shares do not sum to 100.",
    }),
    needControl: i18n._({
      id: "experiments.needControl",
      message: "Exactly one variant must be the control.",
      comment: "Error: not exactly one control.",
    }),
    holdoutLabel: i18n._({
      id: "experiments.holdoutLabel",
      message: "Holdout in percent",
      comment: "Label of the holdout field.",
    }),
    segmentLabel: i18n._({
      id: "experiments.segmentLabel",
      message: "Audience segments",
      comment: "Label of the field that lists the segments an experiment targets.",
    }),
    segmentHelp: i18n._({
      id: "experiments.segmentHelp",
      message:
        "Segment keys separated by commas; a device in any of them is eligible. Leave empty to reach every subject.",
      comment: "Help under the segment field.",
    }),
    attributesLabel: i18n._({
      id: "experiments.attributesLabel",
      message: "Attribute conditions",
      comment: "Label of the field with the attribute conditions of an experiment's audience.",
    }),
    attributesHelp: i18n._({
      id: "experiments.attributesHelp",
      message:
        "One per line: attribute, operator, value, for example os eq ios. A device must meet every condition. Lists use commas: locale in de,de-AT.",
      comment: "Help under the attribute conditions field. Keep the attribute names and operators as written.",
    }),
    primariesLabel: i18n._({
      id: "experiments.primariesLabel",
      message: "More primary metric events",
      comment: "Label of the field that lists further primary metrics.",
    }),
    primariesHelp: i18n._({
      id: "experiments.primariesHelp",
      message: "One event per line, analysed like the primary metric.",
      comment: "Help under the further primary metrics field.",
    }),
    invalidTargeting: i18n._({
      id: "experiments.invalidTargeting",
      message:
        "Check the segments (lower-case keys, each once) and the attribute conditions (attribute, operator, value).",
      comment: "Error shown when the audience of a draft is malformed.",
    }),
    invalidMetrics: i18n._({
      id: "experiments.invalidMetrics",
      message: "Metric events are names such as purchase or add_to_cart, one per line.",
      comment: "Error shown when a metric event name is malformed.",
    }),
    limitsExceeded: i18n._({
      id: "experiments.limitsExceeded",
      message: "The draft has more segments, conditions or metrics than the limits allow.",
      comment: "Error shown when the audience or the metrics of a draft exceed the limits.",
    }),
    primaryEvent: i18n._({
      id: "experiments.primaryEvent",
      message: "Primary metric event",
      comment: "Label of the primary event field.",
    }),
    primaryKind: i18n._({
      id: "experiments.primaryKind",
      message: "Metric kind",
      comment: "Label of the metric kind select.",
    }),
    kindProportion: i18n._({
      id: "experiments.kindProportion",
      message: "Share of subjects",
      comment: "Metric kind option.",
    }),
    kindMean: i18n._({ id: "experiments.kindMean", message: "Mean of a property", comment: "Metric kind option." }),
    directionLabel: i18n._({
      id: "experiments.directionLabel",
      message: "Improvement",
      comment: "Label of the metric direction select.",
    }),
    directionIncrease: i18n._({
      id: "experiments.directionIncrease",
      message: "Increase",
      comment: "Direction option.",
    }),
    directionDecrease: i18n._({
      id: "experiments.directionDecrease",
      message: "Decrease",
      comment: "Direction option.",
    }),
    guardrailEvent: i18n._({
      id: "experiments.guardrailEvent",
      message: "Guardrail events, one per line",
      comment: "Label of the field that lists the guardrail metric events.",
    }),
    minimumSample: i18n._({
      id: "experiments.minimumSample",
      message: "Subjects per variant before a result",
      comment: "Label of the minimum sample field.",
    }),
    startLabel: i18n._({ id: "experiments.startLabel", message: "Start", comment: "Label of the start date field." }),
    endLabel: i18n._({ id: "experiments.endLabel", message: "End", comment: "Label of the end date field." }),
    invalidForm: i18n._({
      id: "experiments.invalidForm",
      message: "Fix the marked fields before creating the experiment.",
      comment: "Error under the wizard.",
    }),
    resultsTitle: i18n._({
      id: "experiments.resultsTitle",
      message: "Experiment",
      comment: "Heading of the experiment page.",
    }),
    definition: i18n._({
      id: "experiments.definition",
      message: "Definition",
      comment: "Heading of the definition section.",
    }),
    results: i18n._({ id: "experiments.results", message: "Results", comment: "Heading of the results section." }),
    noResults: i18n._({
      id: "experiments.noResults",
      message: "No results yet.",
      comment: "Shown while the experiment has no results.",
    }),
    colVariant: i18n._({ id: "experiments.colVariant", message: "Variant", comment: "Column heading." }),
    colSubjects: i18n._({ id: "experiments.colSubjects", message: "Subjects", comment: "Column heading." }),
    colShare: i18n._({ id: "experiments.colShare", message: "Share", comment: "Column heading." }),
    colMean: i18n._({ id: "experiments.colMean", message: "Mean", comment: "Column heading." }),
    colDiff: i18n._({ id: "experiments.colDiff", message: "Difference", comment: "Column heading." }),
    colInterval: i18n._({ id: "experiments.colInterval", message: "Interval", comment: "Column heading." }),
    colP: i18n._({ id: "experiments.colP", message: "p-value", comment: "Column heading." }),
    colVerdict: i18n._({ id: "experiments.colVerdict", message: "Verdict", comment: "Column heading." }),
    improved: i18n._({ id: "experiments.improved", message: "Improved", comment: "Verdict of a comparison." }),
    worsened: i18n._({ id: "experiments.worsened", message: "Worsened", comment: "Verdict of a comparison." }),
    inconclusive: i18n._({
      id: "experiments.inconclusive",
      message: "Inconclusive",
      comment: "Verdict of a comparison.",
    }),
    guardrailTripped: i18n._({
      id: "experiments.guardrailTripped",
      message: "Guardrail tripped",
      comment: "Verdict: a guardrail regressed beyond its limit.",
    }),
    primaryMetric: i18n._({ id: "experiments.primaryMetric", message: "Primary metric", comment: "Heading." }),
    guardrails: i18n._({ id: "experiments.guardrails", message: "Guardrails", comment: "Heading." }),
    mismatch: i18n._({
      id: "experiments.mismatch",
      message: "Sample ratio mismatch: the observed split differs from the planned one. Do not trust the results.",
      comment: "Warning shown on a sample ratio mismatch.",
    }),
    decision: i18n._({ id: "experiments.decision", message: "Decision", comment: "Heading of the decision section." }),
    start: i18n._({
      id: "experiments.start",
      message: "Start experiment",
      comment: "Button that starts the experiment.",
    }),
    stop: i18n._({ id: "experiments.stop", message: "Stop experiment", comment: "Button that stops the experiment." }),
    ship: i18n._({ id: "experiments.ship", message: "Ship this variant", comment: "Button that ships a variant." }),
    shipLabel: i18n._({
      id: "experiments.shipLabel",
      message: "Release label",
      comment: "Label of the label field of a shipped variant.",
    }),
    shipped: i18n._({
      id: "experiments.shipped",
      message: "Shipped as a publish job.",
      comment: "Shown after a variant was shipped.",
    }),
    flagsTitle: i18n._({
      id: "experiments.flagsTitle",
      message: "Feature flags",
      comment: "Heading of the flags page.",
    }),
    flagsCaption: i18n._({
      id: "experiments.flagsCaption",
      message: "Flags of this environment: a typed value with a default and values per segment.",
      comment: "Caption of the flags page.",
    }),
    flagKey: i18n._({ id: "experiments.flagKey", message: "Flag key", comment: "Label of the flag key field." }),
    flagType: i18n._({ id: "experiments.flagType", message: "Type", comment: "Label of the flag type select." }),
    typeBool: i18n._({ id: "experiments.typeBool", message: "Boolean", comment: "Flag type." }),
    typeNumber: i18n._({ id: "experiments.typeNumber", message: "Number", comment: "Flag type." }),
    typeString: i18n._({ id: "experiments.typeString", message: "String", comment: "Flag type." }),
    typeJson: i18n._({ id: "experiments.typeJson", message: "JSON", comment: "Flag type." }),
    flagDescription: i18n._({
      id: "experiments.flagDescription",
      message: "Description",
      comment: "Label of the flag description field.",
    }),
    flagDefault: i18n._({
      id: "experiments.flagDefault",
      message: "Default value (JSON)",
      comment: "Label of the flag default field.",
    }),
    colDefault: i18n._({ id: "experiments.colDefault", message: "Default", comment: "Column heading." }),
    colSegments: i18n._({
      id: "experiments.colSegments",
      message: "Values per segment",
      comment: "Column heading: the segments a flag has its own value for.",
    }),
    segmentValuesHeading: i18n._({
      id: "experiments.segmentValuesHeading",
      message: "Values per segment",
      comment: "Heading of the flag form's list of per-segment values.",
    }),
    segmentValuesHelp: i18n._({
      id: "experiments.segmentValuesHelp",
      message: "The first segment a device belongs to decides; devices in none get the default.",
      comment: "Help under the per-segment values of a flag.",
    }),
    segmentNameLabel: i18n._({
      id: "experiments.segmentNameLabel",
      message: "Segment key",
      comment: "Label of the segment field of one per-segment flag value.",
    }),
    segmentValueLabel: i18n._({
      id: "experiments.segmentValueLabel",
      message: "Value for the segment (JSON)",
      comment: "Label of the value field of one per-segment flag value.",
    }),
    addSegmentValue: i18n._({
      id: "experiments.addSegmentValue",
      message: "Add segment value",
      comment: "Button that adds a per-segment value to a flag.",
    }),
    removeSegmentValue: i18n._({
      id: "experiments.removeSegmentValue",
      message: "Remove",
      comment: "Button that removes a per-segment value of a flag.",
    }),
    badSegmentValue: i18n._({
      id: "experiments.badSegmentValue",
      message: "Each segment needs a key, and its value must be valid JSON.",
      comment: "Error under the per-segment values of a flag.",
    }),
    colType: i18n._({ id: "experiments.colType", message: "Type", comment: "Column heading." }),
    saveFlag: i18n._({ id: "experiments.saveFlag", message: "Save flag", comment: "Button that saves a flag." }),
    editFlag: i18n._({
      id: "experiments.editFlag",
      message: "Edit",
      comment: "Button that loads a flag into the form.",
    }),
    deleteFlag: i18n._({ id: "experiments.deleteFlag", message: "Delete", comment: "Button that deletes a flag." }),
    segmentsLink: i18n._({
      id: "experiments.segmentsLink",
      message: "Segments",
      comment: "Tab of the Experiments area that lists the app's segments.",
    }),
    segmentsTitle: i18n._({
      id: "experiments.segmentsTitle",
      message: "Segments",
      comment: "Title of the page that lists the app's segments.",
    }),
    segmentsCaption: i18n._({
      id: "experiments.segmentsCaption",
      message: "Named audiences of the app. Flags, experiments and rollouts name a segment by its key.",
      comment: "Caption of the segments page.",
    }),
    noSegments: i18n._({
      id: "experiments.noSegments",
      message: "No segments yet.",
      comment: "Shown when the app has no segment.",
    }),
    segmentKeyField: i18n._({
      id: "experiments.segmentKeyField",
      message: "Segment key",
      comment: "Label of the key of a segment, and the heading of its column.",
    }),
    segmentNameField: i18n._({
      id: "experiments.segmentNameField",
      message: "Name",
      comment: "Label of the name of a segment, and the heading of its column.",
    }),
    segmentDescriptionField: i18n._({
      id: "experiments.segmentDescriptionField",
      message: "Description",
      comment: "Label of the description of a segment.",
    }),
    segmentConditionsField: i18n._({
      id: "experiments.segmentConditionsField",
      message: "Conditions",
      comment: "Label of the conditions of a segment, one per line.",
    }),
    segmentConditionsHelp: i18n._({
      id: "experiments.segmentConditionsHelp",
      message:
        "One condition per line, all of which must hold: an attribute, an operator and a value, such as user.segment eq beta or region in DE, AT.",
      comment: "Help under the conditions of a segment. Do not translate the example attributes, operators and values.",
    }),
    badSegmentKey: i18n._({
      id: "experiments.badSegmentKey",
      message: "A segment key is lower case letters, digits and hyphens, and starts with a letter.",
      comment: "Shown when a segment key is not valid.",
    }),
    badSegmentConditions: i18n._({
      id: "experiments.badSegmentConditions",
      message:
        "Each line must be an attribute (build, runtimeVersion, os, osVersion, deviceClass, locale, region, channel or user.<name>), one of eq, neq, in, notIn, lt, lte, gt, gte, and a value.",
      comment:
        "Shown when a line of the conditions is not a condition. Do not translate the attributes or the operators.",
    }),
    undeclaredUserAttributes: (names: string, declared: string) =>
      i18n._({
        id: "experiments.undeclaredUserAttributes",
        message:
          "The app's user context does not declare {names}, so no build can target it. Declare it in the app's settings or use one the app declares: {declared}.",
        comment:
          "Shown when a condition names a user attribute the app does not declare. {names} and {declared} are lists of user.<name> attributes; {declared} may be the word for none.",
        values: { names, declared },
      }),
    noUserAttributes: i18n._({
      id: "experiments.noUserAttributes",
      message: "none",
      comment: "Stands for an empty list of declared user attributes in the message about an undeclared one.",
    }),
    segmentRuleHead: i18n._({
      id: "experiments.segmentRuleHead",
      message: "Conditions",
      comment: "Heading of the column with the conditions of each segment.",
    }),
    segmentRuleComplex: i18n._({
      id: "experiments.segmentRuleComplex",
      message: "A rule with groups: edit it in the app's JSON editor.",
      comment: "Shown instead of the conditions of a segment whose rule has any-of or nested groups.",
    }),
    newSegmentHeading: i18n._({
      id: "experiments.newSegmentHeading",
      message: "New segment",
      comment: "Heading of the form that creates a segment.",
    }),
    editSegmentHeading: (key: string) =>
      i18n._({
        id: "experiments.editSegmentHeading",
        message: "Edit segment {key}",
        comment: "Heading of the form that edits a segment.",
        values: { key },
      }),
    saveSegment: i18n._({
      id: "experiments.saveSegment",
      message: "Save segment",
      comment: "Button that saves a segment to the app's draft.",
    }),
    cancelEdit: i18n._({
      id: "experiments.cancelEdit",
      message: "Cancel",
      comment: "Button that leaves the edit of a segment without saving.",
    }),
    declaredHeading: i18n._({
      id: "experiments.declaredHeading",
      message: "Flags the app declares",
      comment: "Heading of the list of flags the app document declares that have no values in this environment yet.",
    }),
    declaredHelp: i18n._({
      id: "experiments.declaredHelp",
      message:
        "Devices use the app's default until a flag has values here. Set values to change one without a release.",
      comment: "Explains the list of flags the app declares.",
    }),
    setValues: i18n._({
      id: "experiments.setValues",
      message: "Set values",
      comment: "Button that fills the flag form from a flag the app declares.",
    }),
    setValuesNamed: (key: string) =>
      i18n._({
        id: "experiments.setValuesNamed",
        message: "Set values of {key}",
        comment: "Accessible name of the button that fills the flag form from a declared flag.",
        values: { key },
      }),
    undeclaredFlag: (key: string) =>
      i18n._({
        id: "experiments.undeclaredFlag",
        message: "The app declares no flag {key}: devices ignore its values.",
        comment: "Warning under the flag key when the app document does not declare that flag.",
        values: { key },
      }),
    flagTypeDiffers: (key: string, type: string) =>
      i18n._({
        id: "experiments.flagTypeDiffers",
        message: "The app declares {key} as {type}: devices ignore values of another type.",
        comment:
          "Warning under the flag type when it does not fit the type the app document declares. {type} is a PXL type such as int.",
        values: { key, type },
      }),
    noFlags: i18n._({
      id: "experiments.noFlags",
      message: "No flags yet.",
      comment: "Shown when the environment has no flag.",
    }),
    badJson: i18n._({
      id: "experiments.badJson",
      message: "The default value must be valid JSON.",
      comment: "Error under the flag default field.",
    }),
    forKey: (key: string) =>
      i18n._({
        id: "experiments.forKey",
        message: "Experiment {key}",
        comment: "Heading of one experiment.",
        values: { key },
      }),
    removeNamed: (name: string) =>
      i18n._({
        id: "experiments.removeNamed",
        message: "Remove variant {name}",
        comment: "Accessible name of a remove button.",
        values: { name },
      }),
    editNamed: (key: string) =>
      i18n._({
        id: "experiments.editNamed",
        message: "Edit {key}",
        comment: "Accessible name of an edit button.",
        values: { key },
      }),
    deleteNamed: (key: string) =>
      i18n._({
        id: "experiments.deleteNamed",
        message: "Delete {key}",
        comment: "Accessible name of a delete button.",
        values: { key },
      }),
    removeSegmentNamed: (position: number) =>
      i18n._({
        id: "experiments.removeSegmentNamed",
        message: "Remove segment value {position}",
        comment: "Accessible name of the remove button of one per-segment flag value.",
        values: { position },
      }),
    shipNamed: (name: string) =>
      i18n._({
        id: "experiments.shipNamed",
        message: "Ship {name}",
        comment: "Accessible name of a ship button.",
        values: { name },
      }),
  };
}

export type ExperimentsMessages = ReturnType<typeof experimentsMessages>;

/** The names of the experiment states, keyed by the enum value. */
export function stateNames(m: ExperimentsMessages): Readonly<Record<number, string>> {
  return { 1: m.stateDraft, 2: m.stateRunning, 3: m.stateStopped, 4: m.stateConcluded };
}
