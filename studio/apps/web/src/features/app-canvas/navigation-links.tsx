// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input } from "@plux/ui";
import { type ReactNode, useState } from "react";
import { FieldGrid, SheetSection } from "../../components/editor-sheet.tsx";
import type { Json } from "../designers/use-document.ts";
import type { AppNavigationMessages } from "./app-navigation.messages.ts";
import { type Fault, hostFault, listOf, type Navigation, pathFault, schemeFault } from "./app-navigation.model.ts";
import { CommitField, errorAt, type FormContext, PageField, ValueList } from "./navigation-fields.tsx";

/** Shown as they are: what a person types, not words of a language. */
const ROUTE_ADDRESS = "https://…/p/<route>";
const PATH_EXAMPLE = "/places/{name}";
const LINKS = "/navigation/deepLinks";

function pathText(fault: Fault | undefined, m: AppNavigationMessages): string | undefined {
  switch (fault) {
    case undefined:
      return undefined;
    case "form":
      return m.pathForm(PATH_EXAMPLE);
    case "reserved":
      return m.pathReserved;
    case "taken":
      return m.taken;
  }
}

/** The names of the parameters of a route's page, which a path can name in braces. */
function paramsOf(form: FormContext, route: string): string | undefined {
  const params = form.targets.find((t) => t.route === route)?.params ?? [];
  return params.length === 0 ? undefined : form.m.pathParams(params.join(", "));
}

function NewPath(props: {
  readonly form: FormContext;
  readonly paths: readonly string[];
  readonly onAdd: (path: string, route: string) => void;
}): ReactNode {
  const { form } = props;
  const { m } = form;
  const [path, setPath] = useState("");
  const [route, setRoute] = useState("");
  const fault = path === "" ? undefined : pathText(pathFault(path, props.paths), m);
  return (
    <>
      <FieldGrid>
        <Field label={m.newPath} error={fault}>
          <Input value={path} dir="ltr" disabled={!form.canEdit} onChange={(e) => setPath(e.currentTarget.value)} />
        </Field>
        <PageField
          form={form}
          label={m.newPathPage}
          route={route}
          pagesOnly
          description={paramsOf(form, route)}
          onPick={setRoute}
        />
      </FieldGrid>
      <div>
        <Button
          variant="secondary"
          disabled={!form.canEdit || path === "" || route === "" || fault !== undefined}
          onClick={() => {
            props.onAdd(path, route);
            setPath("");
            setRoute("");
          }}
        >
          <Icon name="plus" />
          {m.addPath}
        </Button>
      </div>
    </>
  );
}

/** The links the app answers (NAV-008): its hosts and schemes, and the paths that open its pages. */
export function DeepLinks(props: {
  readonly form: FormContext;
  readonly nav: Navigation;
  readonly write: (recipe: (nav: Json) => void) => void;
}): ReactNode {
  const { form, nav, write } = props;
  const { m } = form;
  const paths = nav.routes.map((r) => r.path);
  const set = (at: number, field: "path" | "route", value: string) =>
    write((draft) => {
      const entry = listOf(draft, "routes")[at] as Json | undefined;
      if (entry !== undefined) {
        entry[field] = value;
      }
    });
  return (
    <SheetSection title={m.links} description={m.linksHelp(ROUTE_ADDRESS)} icon="navigation-arrow">
      <ul className="flex flex-col gap-3">
        {nav.routes.map((r) => {
          const at = `${LINKS}/routes/${r.at}`;
          return (
            <li key={r.at} aria-label={m.pathNamed(r.path)} className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <FieldGrid>
                  <CommitField
                    label={m.path}
                    value={r.path}
                    fault={(text) =>
                      pathText(
                        pathFault(
                          text,
                          paths.filter((p) => p !== r.path),
                        ),
                        m,
                      )
                    }
                    error={errorAt(form, `${at}/path`)}
                    canEdit={form.canEdit}
                    onCommit={(text) => set(r.at, "path", text)}
                  />
                  <PageField
                    form={form}
                    label={m.page}
                    route={r.route}
                    pagesOnly
                    description={paramsOf(form, r.route)}
                    error={errorAt(form, `${at}/route`)}
                    onPick={(route) => set(r.at, "route", route)}
                  />
                </FieldGrid>
              </div>
              <Button
                variant="ghost"
                size="sm"
                aria-label={m.removePath(r.path)}
                disabled={!form.canEdit}
                onClick={() => write((draft) => void listOf(draft, "routes").splice(r.at, 1))}
              >
                <Icon name="trash" />
              </Button>
            </li>
          );
        })}
      </ul>
      <NewPath
        form={form}
        paths={paths}
        onAdd={(path, route) => write((draft) => void listOf(draft, "routes").push({ path, route }))}
      />
      <FieldGrid>
        <ValueList
          form={form}
          title={m.hosts}
          none={m.noHosts}
          values={nav.hosts}
          pointer={`${LINKS}/hosts`}
          newLabel={m.newHost}
          addLabel={m.addHost}
          removeLabel={m.removeHost}
          fault={(text) => {
            const fault = hostFault(text, nav.hosts);
            return fault === undefined ? undefined : fault === "taken" ? m.taken : m.hostForm;
          }}
          onAdd={(host) => write((draft) => void listOf(draft, "hosts").push(host))}
          onRemove={(at) => write((draft) => void listOf(draft, "hosts").splice(at, 1))}
        />
        <ValueList
          form={form}
          title={m.schemes}
          none={m.noSchemes}
          values={nav.schemes}
          pointer={`${LINKS}/schemes`}
          newLabel={m.newScheme}
          addLabel={m.addScheme}
          removeLabel={m.removeScheme}
          fault={(text) => {
            const fault = schemeFault(text, nav.schemes);
            return fault === undefined
              ? undefined
              : fault === "taken"
                ? m.taken
                : fault === "reserved"
                  ? m.schemeReserved
                  : m.schemeForm;
          }}
          onAdd={(scheme) => write((draft) => void listOf(draft, "schemes").push(scheme))}
          onRemove={(at) => write((draft) => void listOf(draft, "schemes").splice(at, 1))}
        />
      </FieldGrid>
    </SheetSection>
  );
}
