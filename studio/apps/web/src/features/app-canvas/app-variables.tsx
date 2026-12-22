// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { Button, Dialog, Field, Icon, Input } from "@plux/ui";
import type { Problem } from "@plux/validator";
import { useRouteContext } from "@tanstack/react-router";
import { type ReactNode, useMemo, useState } from "react";
import { FieldGrid, SheetEmpty, SheetLayout, SheetSection } from "../../components/editor-sheet.tsx";
import type { RouterContext } from "../../router.tsx";
import { designerMessages } from "../designers/designers.messages.ts";
import { ProblemList } from "../designers/parts.tsx";
import { isObject, type Json, useCheck, useDocumentValue } from "../designers/use-document.ts";
import { useCanEdit, useEditSession } from "../editor/editor-provider.tsx";
import { useAssetNames } from "../plugin-canvas/use-asset-facts.ts";
import { useFunctionList, useValidation } from "../problems/use-validation.ts";
import { browserValidator } from "../problems/validator-client.ts";
import { appCanvasMessages } from "./app-canvas.messages.ts";

type Messages = ReturnType<typeof appCanvasMessages>;

/** A variable `app.json` declares (SCH-020): its type and whether it is sensitive. */
interface Variable {
  readonly type: string;
  readonly sensitive: boolean;
}

/** An environment of `app.json` with the values it gives the variables, in the document's order. */
interface Environment {
  readonly key: string;
  readonly name: string;
  readonly values: Json;
}

/** The app's declared variables by name. */
export function declaredVariables(app: Json | undefined): ReadonlyMap<string, Variable> {
  const list = Array.isArray(app?.["variables"]) ? (app["variables"] as unknown[]) : [];
  return new Map(
    list
      .filter(isObject)
      .filter((v) => typeof v["name"] === "string")
      .map((v) => [
        String(v["name"]),
        { type: typeof v["type"] === "string" ? v["type"] : "", sensitive: v["sensitive"] === true },
      ]),
  );
}

/** The app's environments with their values. */
export function environmentsOf(app: Json | undefined): Environment[] {
  const list = Array.isArray(app?.["environments"]) ? (app["environments"] as unknown[]) : [];
  return list.filter(isObject).map((e) => ({
    key: String(e["key"] ?? ""),
    name: typeof e["name"] === "string" && e["name"] !== "" ? e["name"] : String(e["key"] ?? ""),
    values: isObject(e["values"]) ? e["values"] : {},
  }));
}

/** A variable's name: `common.schema.json` › `name`, the pattern and length of `environments[].values`' keys. */
const NAME = /^[a-z][a-zA-Z0-9]*$/;
const NAME_LENGTH = 64;

export type NameFault = "format" | "undeclared" | "sensitive" | "taken";

/**
 * Why the server would refuse `name` as a new value of the environment, or undefined: the schema's name, then the
 * compiler's check of the values (`checkVariableValues`) — a declared variable that is not sensitive — and once per
 * environment, since the values are an object.
 */
export function nameFault(name: string, variables: ReadonlyMap<string, Variable>, values: Json): NameFault | undefined {
  if (!NAME.test(name) || name.length > NAME_LENGTH) {
    return "format";
  }
  const variable = variables.get(name);
  if (variable === undefined) {
    return "undeclared";
  }
  if (variable.sensitive) {
    return "sensitive";
  }
  return Object.hasOwn(values, name) ? "taken" : undefined;
}

/** A value as the form shows it: a string as it is, anything else as its JSON. */
export const shownValue = (v: unknown): string => (typeof v === "string" ? v : (JSON.stringify(v) ?? ""));

/**
 * The value the text stands for, for a variable of the type: the text itself for a string, else the JSON it parses as.
 * Text that does not parse stays text, which the validator then reports against the type as the server does.
 */
export function typedValue(text: string, type: string): unknown {
  if (type.replace(/\?$/, "") === "string") {
    return text;
  }
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
}

function faultText(fault: NameFault, name: string, environment: string, m: Messages): string {
  switch (fault) {
    case "format":
      return m.variablesBadName;
    case "undeclared":
      return m.variablesUndeclared(name);
    case "sensitive":
      return m.variablesSensitive(name);
    case "taken":
      return m.variablesTaken(name, environment);
  }
}

/** The fields that give one more variable a value in the environment. */
function AddVariable(props: {
  readonly env: Environment;
  readonly variables: ReadonlyMap<string, Variable>;
  readonly canEdit: boolean;
  readonly onAdd: (name: string, value: unknown) => void;
  readonly m: Messages;
}): ReactNode {
  const { env, m } = props;
  const [name, setName] = useState("");
  const [text, setText] = useState("");
  const fault = name === "" ? undefined : nameFault(name, props.variables, env.values);
  const addable = props.canEdit && name !== "" && fault === undefined;
  return (
    <>
      <FieldGrid>
        <Field label={m.variablesNewName} error={fault === undefined ? undefined : faultText(fault, name, env.name, m)}>
          <Input value={name} dir="ltr" disabled={!props.canEdit} onChange={(e) => setName(e.target.value)} />
        </Field>
        <Field label={m.variablesNewValue}>
          <Input value={text} dir="ltr" disabled={!props.canEdit} onChange={(e) => setText(e.target.value)} />
        </Field>
      </FieldGrid>
      <div>
        <Button
          variant="secondary"
          disabled={!addable}
          onClick={() => {
            props.onAdd(name, typedValue(text, props.variables.get(name)?.type ?? ""));
            setName("");
            setText("");
          }}
        >
          <Icon name="plus" />
          {m.variablesAdd}
        </Button>
      </div>
    </>
  );
}

/**
 * The value each environment gives the app's variables, in a form on the app canvas (STU-117, build log row 501):
 * `app.json` › `environments` › `values`, edited by the app canvas's session under the app lock, every change at once,
 * and checked by the validator against the whole project as the server checks it. The JSON editor stays for the rest
 * of `app.json`, the variables' declarations included. Mounted only while open, so the validator starts only then.
 */
export function AppVariables(props: {
  readonly appId: string;
  /** The app's own documents, which the app canvas's session edits. */
  readonly documents: readonly Document[] | undefined;
  /** The whole project's documents, every plugin's included, for the validator. */
  readonly project: readonly Document[] | undefined;
  readonly onClose: () => void;
}): ReactNode {
  const { i18n } = useLingui();
  const m = useMemo(() => appCanvasMessages(i18n), [i18n]);
  const dm = useMemo(() => designerMessages(i18n), [i18n]);
  const { createValidator = browserValidator } = useRouteContext({ strict: false }) as Pick<
    RouterContext,
    "createValidator"
  >;
  const assetNames = useAssetNames(props.appId);
  const functionList = useFunctionList();
  const validation = useValidation(createValidator, props.project, props.documents, assetNames, functionList);
  const session = useEditSession();
  const canEdit = useCanEdit();
  const { path, value } = useDocumentValue(props.documents, "app.json");
  const check = useCheck(true, path, value, validation.state === "done" ? validation.validatePage : undefined);
  const variables = useMemo(() => declaredVariables(value), [value]);
  const envs = useMemo(() => environmentsOf(value), [value]);
  const problems: readonly Problem[] =
    check.state === "done" ? check.problems.filter((p) => p.path.startsWith("/environments/")) : [];

  const write = (index: number, group: string, recipe: (values: Json) => void) => {
    if (path === undefined || !canEdit) {
      return;
    }
    session.edit(
      path,
      (draft) => {
        const list = draft["environments"];
        const env: unknown = Array.isArray(list) ? (list as unknown[])[index] : undefined;
        if (!isObject(env)) {
          return;
        }
        const values: Json = isObject(env["values"]) ? env["values"] : {};
        recipe(values);
        if (env["values"] !== values) {
          env["values"] = values;
        }
      },
      { group: `env-vars:${index}:${group}` },
    );
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
      size="full"
      title={m.variablesTitle}
      labels={{ close: m.variablesClose }}
      icon="variable"
      flush
    >
      <SheetLayout foot={<ProblemList problems={problems} m={dm} />}>
        <p className="text-caption text-muted-foreground">{m.variablesIntro}</p>
        {!canEdit && <p className="text-caption text-muted-foreground">{dm.readOnly}</p>}
        {envs.map((env, index) => {
          const names = Object.keys(env.values);
          return (
            <SheetSection key={env.key} title={env.name} icon="server">
              {names.length === 0 ? (
                <SheetEmpty icon="variable" title={m.variablesNone} />
              ) : (
                <table aria-label={env.name} className="sheet-grid-table">
                  <thead>
                    <tr>
                      <th scope="col">{m.variablesColName}</th>
                      <th scope="col">{m.variablesColValue}</th>
                      <td />
                    </tr>
                  </thead>
                  <tbody>
                    {names.map((name) => {
                      const variable = variables.get(name);
                      const found = problems.filter((p) => p.path === `/environments/${index}/values/${name}`);
                      return (
                        <tr key={name}>
                          <th scope="row">
                            <span className="font-mono text-xs font-normal">{name}</span>
                          </th>
                          <td>
                            <Input
                              aria-label={m.variablesValueOf(name, env.name)}
                              aria-invalid={found.length > 0 || undefined}
                              type={variable?.sensitive === true ? "password" : "text"}
                              value={variable?.sensitive === true ? "" : shownValue(env.values[name])}
                              dir="ltr"
                              disabled={!canEdit || variable?.sensitive === true}
                              onChange={(e) => {
                                const next = typedValue(e.target.value, variable?.type ?? "");
                                write(index, `${name}:value`, (values) => {
                                  values[name] = next;
                                });
                              }}
                            />
                            {found.map((p) => (
                              <p key={`${p.code}${p.message}`} className="text-caption text-destructive">
                                {p.message}
                              </p>
                            ))}
                          </td>
                          <td>
                            <Button
                              variant="ghost"
                              size="sm"
                              aria-label={m.variablesRemove(name, env.name)}
                              disabled={!canEdit}
                              onClick={() =>
                                write(index, `${name}:remove`, (values) => {
                                  delete values[name];
                                })
                              }
                            >
                              <Icon name="trash" />
                            </Button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
              <AddVariable
                env={env}
                variables={variables}
                canEdit={canEdit}
                m={m}
                onAdd={(name, next) =>
                  write(index, `${name}:add`, (values) => {
                    values[name] = next;
                  })
                }
              />
            </SheetSection>
          );
        })}
      </SheetLayout>
    </Dialog>
  );
}
