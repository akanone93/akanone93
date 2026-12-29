// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { Dialog } from "@plux/ui";
import type { Problem } from "@plux/validator";
import { useRouteContext } from "@tanstack/react-router";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { SheetLayout, SheetSection } from "../../components/editor-sheet.tsx";
import type { RouterContext } from "../../router.tsx";
import { designerMessages } from "../designers/designers.messages.ts";
import { ProblemList } from "../designers/parts.tsx";
import { type Check, type Json, useCheck, useDocumentValue } from "../designers/use-document.ts";
import { useCanEdit, useEditSession } from "../editor/editor-provider.tsx";
import { useAssetNames } from "../plugin-canvas/use-asset-facts.ts";
import { declaredNativeRoutes, useNativeRoutes } from "../plugin-canvas/use-native-widgets.ts";
import { useFunctionList, useValidation } from "../problems/use-validation.ts";
import { browserValidator } from "../problems/validator-client.ts";
import { loadedDocs } from "../safety/index.ts";
import { appNavigationMessages } from "./app-navigation.messages.ts";
import { editNavigation, findingsAt, readNavigation, targetsOf, translationsOf } from "./app-navigation.model.ts";
import { errorAt, type FormContext, PageField } from "./navigation-fields.tsx";
import { DeepLinks } from "./navigation-links.tsx";
import { Shells } from "./navigation-shells.tsx";

/**
 * The findings on the navigation as it is now. A save checks the same document again: its findings stay meanwhile, so
 * that no field moves under the pointer.
 */
function useFindings(check: Check, value: Json | undefined): readonly Problem[] {
  const [last, setLast] = useState<Extract<Check, { state: "done" }> | undefined>(undefined);
  useEffect(() => {
    if (check.state === "done") {
      setLast(check);
    }
  }, [check]);
  const shown = check.state === "done" ? check : last;
  return useMemo(
    () =>
      shown !== undefined && JSON.stringify(shown.of["navigation"]) === JSON.stringify(value?.["navigation"])
        ? findingsAt(shown.problems, "/navigation")
        : [],
    [shown, value],
  );
}

/**
 * The app's navigation in a form on the app canvas (NAV-005, NAV-006, NAV-008, NAV-011, ADR-0040): `app.json` ›
 * `navigation`, edited by the app canvas's session under the app lock, every change at once and an undo step of its
 * own, and checked by the validator against the whole project as the server checks it. Mounted only while open, so the
 * validator starts only then.
 */
export function AppNavigation(props: {
  readonly appId: string;
  /** The app's own documents, which the app canvas's session edits. */
  readonly documents: readonly Document[] | undefined;
  /** The whole project's documents, every plugin's included: the pages to pick, and for the validator. */
  readonly project: readonly Document[] | undefined;
  readonly onClose: () => void;
}): ReactNode {
  const { i18n } = useLingui();
  const m = useMemo(() => appNavigationMessages(i18n), [i18n]);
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
  const nav = useMemo(() => readNavigation(value), [value]);
  const declared = useMemo(() => declaredNativeRoutes(props.project ?? []), [props.project]);
  const nativeRoutes = useNativeRoutes(props.appId, declared);
  const docs = useMemo(() => loadedDocs(props.project ?? []), [props.project]);
  const locale = typeof value?.["defaultLocale"] === "string" ? value["defaultLocale"] : "";
  const translations = useMemo(() => translationsOf(docs, locale), [docs, locale]);
  const targets = useMemo(() => targetsOf(docs, nativeRoutes, translations), [docs, nativeRoutes, translations]);
  const problems = useFindings(check, value);
  const form: FormContext = { canEdit, problems, targets, m };

  const writes = useRef(0);
  const write = (recipe: (nav: Json) => void) => {
    if (path !== undefined && canEdit) {
      writes.current += 1;
      session.edit(path, (draft) => editNavigation(draft, recipe), { group: `navigation:${writes.current}` });
    }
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
      title={m.title}
      labels={{ close: m.close }}
      icon="navigation-arrow"
      flush
    >
      <SheetLayout foot={<ProblemList problems={problems} m={dm} />}>
        <p className="text-caption text-muted-foreground">{m.intro}</p>
        {!canEdit && <p className="text-caption text-muted-foreground">{dm.readOnly}</p>}
        <SheetSection title={m.notFound} description={m.notFoundHelp} icon="warning-circle">
          <PageField
            form={form}
            label={m.notFound}
            route={nav.notFound}
            none={m.notFoundNone}
            error={errorAt(form, "/navigation/notFound")}
            onPick={(route) =>
              write((draft) => {
                if (route === "") {
                  delete draft["notFound"];
                } else {
                  draft["notFound"] = route;
                }
              })
            }
          />
        </SheetSection>
        <DeepLinks form={form} nav={nav} write={write} />
        <Shells form={form} nav={nav} translations={translations} write={write} />
      </SheetLayout>
    </Dialog>
  );
}
