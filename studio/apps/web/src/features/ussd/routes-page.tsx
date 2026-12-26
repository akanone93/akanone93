// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { type App, AppService, type ShortCodeRoutes, UssdService } from "@plux/api";
import { Button, Field, Icon, Input, Select } from "@plux/ui";
import { Alert, AlertDescription } from "@plux/ui/components/alert";
import { Checkbox } from "@plux/ui/components/checkbox";
import { useParams } from "@tanstack/react-router";
import { type ReactElement, useState } from "react";
import { plxCode, reasonOf } from "../../components/refusal.tsx";
import { pageSize, useCan, useOrgId, useRpc } from "../admin/use-admin.ts";
import { Frame, useChange, useUssdQuery } from "./parts.tsx";
import { type Target, TargetFields, Translations } from "./route-fields.tsx";
import { blockedEntry, filled, moved } from "./route-model.ts";
import { ussdMessages } from "./ussd.messages.ts";

/** The code the server gives a change made on an older version. */
const revisionConflict = "PLX-1030";

/**
 * What one short code opens: an app, or the organisation's menu of apps in an order it chooses, and the sub-codes that
 * lead into an app (STU-139, STU-140, USSD-013, USSD-014).
 */
export function RoutesPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const orgId = useOrgId();
  const codeId = (useParams({ strict: false }) as { code?: string }).code ?? "";
  const ussd = useRpc(UssdService);
  const appService = useRpc(AppService);
  const codes = useUssdQuery(["codes", orgId], () => ussd.listShortCodes({ orgId, page: { pageSize } }));
  const routes = useUssdQuery(["routes", codeId], () => ussd.getShortCodeRoutes({ shortCodeId: codeId }));
  const apps = useUssdQuery(["apps", orgId], () => appService.listApps({ organizationId: orgId, page: { pageSize } }));
  const [reloads, setReloads] = useState(0);
  const code = codes.data?.shortCodes.find((c) => c.id === codeId)?.code ?? "";
  const data = routes.data?.routes;
  return (
    <Frame
      id="ussd-routes"
      title={code === "" ? m.routesUnknown : m.routesTitle(code)}
      caption={m.routesCaption}
      loading={routes.isPending || apps.isPending}
      error={routes.error ?? apps.error}
    >
      {data !== undefined && (
        <Editor
          key={`${codeId}:${reloads}`}
          routes={data}
          apps={apps.data?.apps ?? []}
          onReload={async () => {
            await routes.refetch();
            setReloads((n) => n + 1);
          }}
        />
      )}
    </Frame>
  );
}

interface Entry {
  readonly key: number;
  readonly target: Target;
  readonly label: Record<string, string>;
  readonly hidden: boolean;
}

interface Sub {
  readonly key: number;
  readonly code: string;
  readonly target: Target;
  readonly plugin: string;
  readonly route: string;
}

const none: Target = { appId: "", environment: "production" };

const targetOf = (t: { appId: string; environment: string } | undefined): Target =>
  t === undefined ? none : { appId: t.appId, environment: t.environment };

/** The form over one version of the routes; a reload mounts it again with the newer one. */
function Editor({
  routes,
  apps,
  onReload,
}: {
  readonly routes: ShortCodeRoutes;
  readonly apps: readonly App[];
  readonly onReload: () => Promise<void>;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const ussd = useRpc(UssdService);
  const canManage = useCan("ussd.shortcodes.manage");
  const { run, error } = useChange();
  const [version, setVersion] = useState(routes.version);
  const [menuMode, setMenuMode] = useState(routes.menu.length > 0);
  const [app, setApp] = useState(() => targetOf(routes.app));
  const [title, setTitle] = useState<Record<string, string>>(routes.menuTitle);
  const [entries, setEntries] = useState<readonly Entry[]>(() =>
    routes.menu.map((e, key) => ({ key, target: targetOf(e.app), label: e.label, hidden: e.hidden })),
  );
  const [subs, setSubs] = useState<readonly Sub[]>(() =>
    routes.subCodes.map((s, key) => ({
      key,
      code: s.code,
      target: targetOf(s.app),
      plugin: s.plugin,
      route: s.route,
    })),
  );
  const [next, setNext] = useState(() => routes.menu.length + routes.subCodes.length);
  const [dragged, setDragged] = useState<number>();
  const [saved, setSaved] = useState(false);
  const reason = reasonOf(error);
  const blocked = blockedEntry(reason);
  const conflict = plxCode(error) === revisionConflict;
  const nameOf = (t: Target) => apps.find((a) => a.id === t.appId)?.name ?? t.appId;
  const change = (at: number, patch: Partial<Entry>) =>
    setEntries(entries.map((e, i) => (i === at ? { ...e, ...patch } : e)));
  const changeSub = (at: number, patch: Partial<Sub>) =>
    setSubs(subs.map((s, i) => (i === at ? { ...s, ...patch } : s)));
  const save = async () => {
    setSaved(false);
    const done = await run(async () => {
      const answer = await ussd.setShortCodeRoutes({
        expectedVersion: version,
        routes: {
          shortCodeId: routes.shortCodeId,
          ...(menuMode
            ? {
                menuTitle: filled(title),
                menu: entries.map((e) => ({ app: e.target, label: filled(e.label), hidden: e.hidden })),
              }
            : app.appId === ""
              ? {}
              : { app }),
          subCodes: subs.map((s) => ({ code: s.code.trim(), app: s.target, plugin: s.plugin, route: s.route })),
        },
      });
      setVersion(answer.routes?.version ?? version);
    });
    setSaved(done);
  };
  const visible = entries.filter((e) => !e.hidden);
  return (
    <div className="flex flex-col gap-6">
      <Field label={m.opens}>
        <Select
          label={m.opens}
          options={[
            { value: "app", label: m.opensApp },
            { value: "menu", label: m.opensMenu },
          ]}
          value={menuMode ? "menu" : "app"}
          onValueChange={(v) => setMenuMode(v === "menu")}
        />
      </Field>
      {!menuMode && (
        <div className="flex flex-wrap items-end gap-3">
          <TargetFields apps={apps} value={app} onChange={setApp} />
        </div>
      )}
      {menuMode && (
        <section aria-labelledby="ussd-menu" className="flex flex-col gap-3">
          <h2 id="ussd-menu" className="text-label font-medium">
            {m.menu}
          </h2>
          <Translations label={m.menuTitle} value={title} onChange={setTitle} />
          <ol className="flex flex-col gap-3">
            {entries.map((e, at) => (
              <li
                key={e.key}
                aria-label={m.entry(String(at + 1))}
                className="flex flex-col gap-2 rounded-sm border border-hairline p-3"
                onDragOver={(event) => event.preventDefault()}
                onDrop={() => {
                  if (dragged !== undefined) {
                    setEntries(moved(entries, dragged, at));
                    setDragged(undefined);
                  }
                }}
              >
                <div className="flex flex-wrap items-end gap-3">
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    draggable={true}
                    aria-label={m.dragEntry(String(at + 1))}
                    onDragStart={() => setDragged(at)}
                  >
                    <Icon name="dots-six-vertical" />
                  </Button>
                  <TargetFields apps={apps} value={e.target} onChange={(target) => change(at, { target })} />
                  <div className="flex items-center gap-2 text-sm">
                    <Checkbox
                      id={`ussd-hidden-${e.key}`}
                      checked={e.hidden}
                      onCheckedChange={(v) => change(at, { hidden: v === true })}
                    />
                    <label htmlFor={`ussd-hidden-${e.key}`}>{m.hidden}</label>
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    disabled={at === 0}
                    aria-label={m.moveUp(String(at + 1))}
                    onClick={() => setEntries(moved(entries, at, at - 1))}
                  >
                    <Icon name="caret-up" />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    disabled={at === entries.length - 1}
                    aria-label={m.moveDown(String(at + 1))}
                    onClick={() => setEntries(moved(entries, at, at + 1))}
                  >
                    <Icon name="caret-down" />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={() => setEntries(entries.filter((_, i) => i !== at))}
                  >
                    {m.remove}
                  </Button>
                </div>
                <Translations label={m.menuLabel} value={e.label} onChange={(label) => change(at, { label })} />
                {blocked === at + 1 && (
                  <Alert variant="destructive" role="alert">
                    <AlertDescription>{m.entryBlocked(reason)}</AlertDescription>
                  </Alert>
                )}
              </li>
            ))}
          </ol>
          <div>
            <Button
              type="button"
              variant="secondary"
              onClick={() => {
                setEntries([...entries, { key: next, target: none, label: {}, hidden: false }]);
                setNext(next + 1);
              }}
            >
              <Icon name="plus" />
              {m.addEntry}
            </Button>
          </div>
        </section>
      )}
      <section aria-labelledby="ussd-preview" className="flex flex-col gap-1">
        <h2 id="ussd-preview" className="text-label font-medium">
          {m.preview}
        </h2>
        {menuMode ? (
          <div className="w-fit rounded-sm border border-hairline p-3 font-mono text-sm">
            <p>{title["en"] ?? ""}</p>
            <ol>
              {visible.map((e, i) => (
                <li key={e.key}>{`${i + 1}. ${e.label["en"] || nameOf(e.target)}`}</li>
              ))}
            </ol>
          </div>
        ) : (
          <p className="text-sm text-muted-foreground">{app.appId === "" ? "" : m.previewApp(nameOf(app))}</p>
        )}
      </section>
      <section aria-labelledby="ussd-subcodes" className="flex flex-col gap-3">
        <h2 id="ussd-subcodes" className="text-label font-medium">
          {m.subCodes}
        </h2>
        {subs.map((s, at) => (
          <div key={s.key} className="flex flex-wrap items-end gap-3">
            <Field label={m.subCode}>
              <Input value={s.code} onChange={(e) => changeSub(at, { code: e.target.value })} />
            </Field>
            <TargetFields apps={apps} value={s.target} onChange={(target) => changeSub(at, { target })} />
            <Field label={m.plugin}>
              <Input value={s.plugin} onChange={(e) => changeSub(at, { plugin: e.target.value })} />
            </Field>
            <Field label={m.page}>
              <Input value={s.route} onChange={(e) => changeSub(at, { route: e.target.value })} />
            </Field>
            <Button type="button" variant="ghost" size="sm" onClick={() => setSubs(subs.filter((_, i) => i !== at))}>
              {m.remove}
            </Button>
          </div>
        ))}
        <div>
          <Button
            type="button"
            variant="secondary"
            onClick={() => {
              setSubs([...subs, { key: next, code: "", target: none, plugin: "", route: "" }]);
              setNext(next + 1);
            }}
          >
            <Icon name="plus" />
            {m.addSubCode}
          </Button>
        </div>
      </section>
      {error !== null && (
        <Alert variant="destructive" role="alert">
          <AlertDescription>{conflict ? m.conflict : `${m.saveFailed} ${reason}`}</AlertDescription>
          {conflict && (
            <Button size="sm" variant="secondary" onClick={() => void onReload()}>
              {m.reload}
            </Button>
          )}
        </Alert>
      )}
      {saved && (
        <p role="status" className="text-sm">
          {m.saved}
        </p>
      )}
      <div>
        <Button disabled={!canManage} onClick={() => void save()}>
          {m.save}
        </Button>
      </div>
    </div>
  );
}
