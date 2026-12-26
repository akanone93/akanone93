// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Document } from "@plux/api";
import { AlertDialog, Button, Dialog, Field, Icon, Input, Select } from "@plux/ui";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate, useParams } from "@tanstack/react-router";
import { memo, type ReactNode, useCallback, useEffect, useMemo, useState } from "react";
import { withReason } from "../../components/refusal.tsx";
import { type Command, useScopedCommands } from "../../lib/commands/index.ts";
import { useHandler, WhileOpen } from "../../lib/steady.ts";
import { useApp } from "../../lib/use-app.tsx";
import { aiMessages, useShowsChanges } from "../ai/index.ts";
import { useEditSession, useLock } from "../editor/editor-provider.tsx";
import { instantiateScreen, TemplateStartField } from "../library/canvas/template-start.tsx";
import {
  BlockedDeletePanel,
  buildWhereUsed,
  type ChangeSet,
  checkScreenDelete,
  isBlocked,
  loadedDocs,
  moveScreen,
  type PageInfo,
  pluginRefs,
  RenameWarning,
  redirectIncoming,
  routeChangeEffects,
  TargetPicker,
  TypeToConfirmDialog,
  type Use,
  useChangeSets,
  useProductionRelease,
} from "../safety/index.ts";
import { ActionBar } from "./action-bar.tsx";
import { pluginCanvasMessages } from "./plugin-canvas.messages.ts";
import {
  createScreen,
  deleteScreen,
  duplicateScreen,
  renamedRoute,
  renameScreen,
  type ScreenContext,
  type ScreenResult,
  setEntryScreen,
} from "./screen-actions.ts";
import type { NewPageKind } from "./screens.ts";

/** What renaming `page` to `title` breaks outside Studio: its route may change with it (D27). */
function renameEffects(ctx: ScreenContext, page: PageInfo | undefined, id: string | undefined, title: string) {
  if (page === undefined || id === undefined || title === "") {
    return [];
  }
  return routeChangeEffects(page.route, renamedRoute(ctx, id, title) ?? page.route);
}

/** The screen the bar and the screen actions act on: the selection's, else the one picked in the bar, else the entry. */
function currentScreen(
  props: Pick<ScreensControllerProps, "screens" | "selectedScreen" | "entryPage">,
  picked: string | undefined,
): string | undefined {
  const known = (id: string | undefined) => id !== undefined && props.screens.some((s) => s.id === id);
  if (known(props.selectedScreen)) {
    return props.selectedScreen;
  }
  return known(picked) ? picked : (props.entryPage ?? props.screens[0]?.id);
}

type Dialogue =
  | { kind: "new" }
  | { kind: "rename" }
  | { kind: "delete" }
  | { kind: "move" }
  | { kind: "redirect" }
  | null;

export interface ScreensControllerProps {
  readonly appId: string;
  readonly pluginId: string;
  readonly editorSessionId: string;
  readonly documents: readonly Document[];
  readonly appDocuments: readonly Document[] | undefined;
  readonly screens: readonly { readonly id: string; readonly title: string }[];
  readonly entryPage: string | undefined;
  readonly percent: number;
  /** The canvas, whose zoom the zoom controls follow as it changes. */
  readonly surface?: (() => { readonly viewport: { readonly zoom: number } } | null) | undefined;
  readonly onZoom: (factor: number) => void;
  readonly onFit: () => void;
  /** The map of the canvas, above the zoom controls (C5). */
  readonly viewMap?: ReactNode;
  /** Opens the history overlay (STU-069); the action bar button shows only when given. */
  readonly onHistory?: (() => void) | undefined;
  /** The frame, theme, locale and text scale controls of the preview (STU-058). */
  readonly preview?: ReactNode;
  readonly canSend?: boolean | undefined;
  readonly canPublish?: boolean | undefined;
  /** Opens the publish flow (A1). */
  readonly onPublish: () => void;
  readonly onZoomReset?: (() => void) | undefined;
  /** Opens the experiment wizard on a screen as a page experiment; without it the screen menu offers none. */
  readonly onPageExperiment?: ((pageId: string) => void) | undefined;
  /** Brings a screen into view when it is picked in the bar. */
  readonly onShowScreen?: ((id: string) => void) | undefined;
  /** The start and the end of the top bar (who and where; what the editor reports). */
  readonly identity?: ReactNode;
  readonly status?: ReactNode;
  /** The screen of the canvas selection: the bar and the screen actions follow it. */
  readonly selectedScreen?: string | undefined;
  /** A screen action asked for on the canvas (a double-click on a title, Delete on a selected screen); `n` repeats it. */
  readonly request?: ScreenRequest | undefined;
  /** The pointer tool and its switch in the bar. */
  readonly tool?: "select" | "hand" | "interact";
  readonly onTool?: (tool: "select" | "hand" | "interact") => void;
  /** The Accessibility view and its switch in the bar (PC-31). */
  readonly a11y?: boolean;
  readonly onA11y?: (on: boolean) => void;
  readonly l10n?: boolean;
  readonly onL10n?: (on: boolean) => void;
  readonly sizes?: boolean;
  readonly onSizes?: (on: boolean) => void;
  /** Every widget's badges (#216). */
  readonly badges?: boolean;
  readonly onBadges?: (on: boolean) => void;
  /** Arrange by flow in the top bar (#241). */
  readonly onArrange?: () => void;
  /** Opens the assistant to make a new screen from a description (AI-010). */
  readonly onAskAi?: () => void;
}

/**
 * A screen action the canvas asks the controller for: from a double-click, Delete on a selected screen, or the screen's
 * header bar (MR-2). A rename with a `title` renames in place, through the dialog only when the route would change.
 */
export interface ScreenRequest {
  readonly kind: "rename" | "delete" | "duplicate" | "move" | "entry";
  readonly screen: string;
  readonly n: number;
  readonly title?: string;
}

const PAGE_KINDS: readonly NewPageKind[] = ["screen", "dialog", "bottomSheet", "fullscreenDialog"];

/** A new page's start: its kind for a blank page, or a template (STU-084). */
function NewPageFields(p: {
  readonly template: string;
  readonly onTemplate: (id: string) => void;
  readonly kind: NewPageKind;
  readonly onKind: (kind: NewPageKind) => void;
}) {
  return (
    <>
      {p.template === "" && <PageKindField value={p.kind} onChange={p.onKind} />}
      <TemplateStartField value={p.template} onChange={p.onTemplate} />
    </>
  );
}

/** The kind of a new page (SCH-022, PC-13): a screen, a dialog, a bottom sheet or a full-screen dialog. */
function PageKindField({
  value,
  onChange,
}: {
  readonly value: NewPageKind;
  readonly onChange: (kind: NewPageKind) => void;
}) {
  const m = pluginCanvasMessages(useLingui().i18n);
  return (
    <Field label={m.pageKindLabel}>
      <Select
        value={value}
        options={PAGE_KINDS.map((k) => ({ value: k, label: m.pageKind(k) }))}
        onValueChange={(v) => onChange(PAGE_KINDS.find((k) => k === v) ?? "screen")}
      />
    </Field>
  );
}

/** Which of the dialogs a dialogue opens: at most one, and all of them stay closed without one. */
function openDialogs(dialogue: Dialogue, blocked: boolean, production: boolean) {
  const kind = dialogue?.kind;
  const deletes = kind === "delete" && !blocked;
  return {
    name: kind === "new" || kind === "rename",
    blocked,
    move: kind === "move",
    redirect: kind === "redirect",
    confirm: deletes && !production,
    confirmByName: deletes && production,
  };
}

/** What the bar's screen controls do, each under one identity so the bar renders only for what it shows (STU-121). */
function useBarActions(
  props: Pick<ScreensControllerProps, "onShowScreen" | "onPageExperiment">,
  current: string | undefined,
  setPicked: (id: string) => void,
  open: (kind: "new" | "rename" | "move" | "delete") => void,
) {
  // The picker reports its value again as it settles: only a different screen is a pick.
  const pick = useHandler((id: string) => {
    if (id !== current) {
      setPicked(id);
      props.onShowScreen?.(id);
    }
  });
  const newScreen = useHandler(() => open("new"));
  const act = useHandler((action: "rename" | "move" | "delete" | "experiment") => {
    if (action !== "experiment") {
      open(action);
    } else if (current !== undefined) {
      props.onPageExperiment?.(current);
    }
  });
  return { pick, newScreen, act };
}

/**
 * The action bar, the screen dialogs and the screen commands of one open plugin (S2.7), with the
 * safety rules of F13: every delete checks the where-used index and opens the blocked-delete panel
 * with its assisted fixes (STU-070, STU-071), a rename lists what a route change breaks (D27),
 * deleting in an app with a production release asks for the name (STU-074), and a screen moves to
 * another plugin as one change set (D23).
 */
function Controller(props: ScreensControllerProps): ReactNode {
  const { i18n } = useLingui();
  const m = pluginCanvasMessages(i18n);
  const ai = aiMessages(i18n);
  const { session: app } = useApp();
  const transport = app.transport;
  const session = useEditSession();
  const lock = useLock();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const params = useParams({ strict: false }) as { org?: string };
  const production = useProductionRelease(props.appId);
  const openPlugin = useMemo(
    () => ({ pluginId: props.pluginId, lock, edit: session }),
    [props.pluginId, lock, session],
  );
  const applyChanges = useChangeSets(props.appId, props.editorSessionId, openPlugin);
  const [picked, setPicked] = useState<string | undefined>();
  const [dialogue, setDialogue] = useState<Dialogue>(null);
  const [title, setTitle] = useState("");
  const [templateId, setTemplateId] = useState("");
  const [newKind, setNewKind] = useState<NewPageKind>("screen");
  const [message, setMessage] = useState<string | null>(null);
  // What the canvas shows of a proposal is not in the draft: copied or moved from there it would get in unasked (AI-005).
  const held = useShowsChanges() ? ai.decideFirst : undefined;
  const current = currentScreen(props, picked);
  const currentTitle = props.screens.find((s) => s.id === current)?.title ?? "";
  const ctx: ScreenContext = useMemo(
    () => ({ plugin: [...props.documents], app: props.appDocuments ?? [] }),
    [props.documents, props.appDocuments],
  );
  const loaded = useMemo(
    () => loadedDocs(props.appDocuments ?? props.documents),
    [props.appDocuments, props.documents],
  );
  const index = useMemo(() => buildWhereUsed(loaded), [loaded]);
  const page = current === undefined ? undefined : index.pages.get(current);
  const check = useMemo(
    () => (current === undefined ? undefined : checkScreenDelete(index, current)),
    [index, current],
  );

  const finish = useCallback(
    async (result: ScreenResult | Promise<ScreenResult>) => {
      const r = await result;
      if (r.ok) {
        setMessage(null);
        await Promise.all([
          queryClient.invalidateQueries({ queryKey: ["plugin-documents", props.appId, props.pluginId] }),
          queryClient.invalidateQueries({ queryKey: ["project-documents", props.appId] }),
        ]);
        return true;
      }
      setMessage(r.reason === "offline" ? m.offline : r.reason === "pending" ? m.pendingSave : m.writeFailed);
      return false;
    },
    [queryClient, props.appId, props.pluginId, m.offline, m.pendingSave, m.writeFailed],
  );

  const applyAndClose = useCallback(
    async (changeSet: ChangeSet) => {
      const result = await applyChanges(changeSet);
      setMessage(result.ok ? null : withReason(m.changeRefused, result.error));
      if (result.ok) {
        setDialogue(null);
      }
    },
    [applyChanges, m.changeRefused],
  );

  const open = useCallback(
    (kind: "new" | "rename" | "delete" | "move", screen?: string) => {
      setMessage(held ?? null);
      if (held !== undefined) {
        return;
      }
      setTemplateId("");
      const named = screen === undefined ? currentTitle : (props.screens.find((x) => x.id === screen)?.title ?? "");
      setTitle(kind === "new" ? m.untitled : kind === "rename" ? named : "");
      setDialogue({ kind });
    },
    [held, m.untitled, currentTitle, props.screens],
  );
  const request = props.request;
  /** Runs a request: a duplicate or a new entry at once, a rename in place unless its route changes, else a dialogue. */
  const run = (r: ScreenRequest) => {
    if (r.kind === "duplicate") {
      void finish(duplicateScreen(session, ctx, r.screen, m.copySuffix));
    } else if (r.kind === "entry") {
      void finish(Promise.resolve(setEntryScreen(session, ctx, r.screen)));
    } else if (r.kind === "rename" && r.title !== undefined) {
      const text = r.title.trim();
      if (text !== "" && renameEffects(ctx, index.pages.get(r.screen), r.screen, text).length === 0) {
        void finish(Promise.resolve(renameScreen(session, ctx, r.screen, text)));
      } else if (text !== "") {
        // The route would change and break what reaches it (D27): the dialogue shows what, with the new title.
        open("rename", r.screen);
        setTitle(text);
      }
    } else {
      open(r.kind, r.screen);
    }
  };
  // Only a new request acts; the screens changing under an open dialogue must not reopen it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: keyed by the request alone
  useEffect(() => {
    if (request !== undefined && held !== undefined) {
      setMessage(held);
    } else if (request !== undefined && props.screens.some((x) => x.id === request.screen)) {
      setPicked(request.screen);
      run(request);
    }
  }, [request]);

  const duplicate = useCallback(() => {
    if (current !== undefined) {
      void finish(duplicateScreen(session, ctx, current, m.copySuffix));
    }
  }, [session, ctx, current, finish, m.copySuffix]);

  const commands = useMemo<readonly Command[]>(() => {
    const command = (id: string, title: string, run: () => void): Command => ({
      id: `screen.${id}`,
      title,
      group: "screens",
      permission: "plugin.edit",
      ...(held === undefined ? {} : { disabledReason: held }),
      run,
    });
    return [
      command("new", m.newScreen, () => open("new")),
      command("duplicate", m.duplicateScreen, duplicate),
      command("rename", m.renameScreen, () => open("rename")),
      command("move", m.moveScreen, () => open("move")),
      command("delete", m.deleteScreen, () => open("delete")),
    ];
  }, [m.newScreen, m.duplicateScreen, m.renameScreen, m.moveScreen, m.deleteScreen, held, open, duplicate]);
  useScopedCommands("screens", commands);

  const submit = async () => {
    const text = title.trim();
    if (text === "") {
      return;
    }
    const ok =
      dialogue?.kind === "new"
        ? await finish(
            templateId === ""
              ? createScreen(session, ctx, text, undefined, newKind)
              : instantiateScreen(transport, {
                  templateId,
                  appId: props.appId,
                  pluginId: props.pluginId,
                  editorSessionId: props.editorSessionId,
                  key: text
                    .toLowerCase()
                    .replace(/[^a-z0-9]+/g, "-")
                    .replace(/^-+|-+$/g, ""),
                }),
          )
        : current !== undefined && (await finish(Promise.resolve(renameScreen(session, ctx, current, text))));
    if (ok) {
      setDialogue(null);
    }
  };

  const blocked = dialogue?.kind === "delete" && check !== undefined && isBlocked(check);
  const effects = dialogue?.kind === "rename" ? renameEffects(ctx, page, current, title.trim()) : [];
  const otherPlugins = pluginRefs(loaded).filter((p) => p.id !== props.pluginId);
  const goTo = (use: Use) => {
    setDialogue(null);
    void navigate({
      to: "/o/$org/apps/$app/plugins/$plugin",
      params: { org: params.org ?? "", app: props.appId, plugin: use.pluginId },
      search: { focus: use.fromId },
    });
  };
  const doMove = (target: string) => {
    if (current === undefined) {
      return;
    }
    const moved = moveScreen(loaded, index, current, target);
    if (moved.ok) {
      void applyAndClose(moved.changeSet);
      return;
    }
    setMessage(m.moveRefused(m.moveReason(moved.reason)));
    setDialogue(null);
  };
  const doDelete = () => {
    if (current !== undefined) {
      void finish(deleteScreen(session, ctx, current)).then((ok) => ok && setDialogue(null));
    }
  };

  const { pick, newScreen, act } = useBarActions(props, current, setPicked, open);
  const shows = openDialogs(dialogue, blocked, production);

  const labels = { close: m.close };
  const titleField = (
    <form
      className="flex flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <Field label={m.screenTitle}>
        <Input value={title} onChange={(e) => setTitle(e.target.value)} />
      </Field>
      {dialogue?.kind === "new" && (
        <NewPageFields template={templateId} onTemplate={setTemplateId} kind={newKind} onKind={setNewKind} />
      )}
      <RenameWarning effects={effects} />
      <Button type="submit">{dialogue?.kind === "new" ? m.create : m.rename}</Button>
      {dialogue?.kind === "new" && props.onAskAi !== undefined && (
        <Button
          variant="ghost"
          onClick={() => {
            setDialogue(null);
            props.onAskAi?.();
          }}
        >
          <Icon name="sparkle" />
          {ai.fromPrompt}
        </Button>
      )}
    </form>
  );

  return (
    <>
      <ActionBar
        {...(props.tool === undefined ? {} : { tool: props.tool })}
        {...(props.onTool === undefined ? {} : { onTool: props.onTool })}
        a11y={props.a11y}
        onA11y={props.onA11y}
        l10n={props.l10n}
        onL10n={props.onL10n}
        sizes={props.sizes}
        onSizes={props.onSizes}
        badges={props.badges}
        onBadges={props.onBadges}
        onArrange={props.onArrange}
        percent={props.percent}
        surface={props.surface}
        onZoom={props.onZoom}
        onFit={props.onFit}
        viewMap={props.viewMap}
        screens={props.screens}
        current={current}
        onCurrent={pick}
        onZoomReset={props.onZoomReset}
        identity={props.identity}
        status={props.status}
        onNewScreen={newScreen}
        onScreenAction={act}
        canExperiment={props.onPageExperiment !== undefined}
        onHistory={props.onHistory}
        preview={props.preview}
        canSend={props.canSend}
        canPublish={props.canPublish}
        onPublish={props.onPublish}
      />
      {message !== null && (held !== undefined || message !== ai.decideFirst) && (
        <p role="alert" className="absolute inset-x-0 bottom-20 text-center text-body">
          {message}
        </p>
      )}
      <WhileOpen open={shows.name}>
        <Dialog
          open={shows.name}
          onOpenChange={(o) => !o && setDialogue(null)}
          title={dialogue?.kind === "new" ? m.newScreen : m.renameScreen}
          labels={labels}
        >
          {titleField}
        </Dialog>
      </WhileOpen>
      {check !== undefined && (
        <WhileOpen open={shows.blocked}>
          <BlockedDeletePanel
            open={shows.blocked}
            check={check}
            onNavigate={goTo}
            onRedirect={() => setDialogue({ kind: "redirect" })}
            onOpenChange={(o) => !o && setDialogue(null)}
          />
        </WhileOpen>
      )}
      <WhileOpen open={shows.move}>
        <TargetPicker
          open={shows.move}
          title={m.moveScreen}
          label={m.moveTarget}
          options={otherPlugins.map((p) => ({ value: p.id, label: p.label }))}
          action={m.move}
          onConfirm={doMove}
          onOpenChange={(o) => !o && setDialogue(null)}
        />
      </WhileOpen>
      <WhileOpen open={shows.redirect}>
        <TargetPicker
          open={shows.redirect}
          title={m.redirectTitle}
          label={m.redirectTarget}
          options={[...index.pages.values()]
            .filter((p) => p.id !== current)
            .map((p) => ({ value: p.route, label: p.title }))}
          action={m.redirect}
          onConfirm={(route) => {
            if (page !== undefined && check !== undefined) {
              void applyAndClose(redirectIncoming(loaded, check.incoming, page, route));
            }
          }}
          onOpenChange={(o) => !o && setDialogue(null)}
        />
      </WhileOpen>
      <WhileOpen open={shows.confirm}>
        <AlertDialog
          open={shows.confirm}
          onOpenChange={(o) => !o && setDialogue(null)}
          title={m.deleteScreen}
          description={m.confirmDelete(currentTitle)}
          labels={{ cancel: m.cancel, confirm: m.delete }}
          onConfirm={doDelete}
        />
      </WhileOpen>
      <WhileOpen open={shows.confirmByName}>
        <TypeToConfirmDialog
          open={shows.confirmByName}
          title={m.deleteScreen}
          description={m.deleteProductionNote(currentTitle)}
          name={page?.key ?? currentTitle}
          action={m.deleteConfirmAction}
          onConfirm={doDelete}
          onOpenChange={(o) => !o && setDialogue(null)}
        />
      </WhileOpen>
    </>
  );
}

/** The controller, rendered only when what it is given changes (STU-121). */
export const ScreensController = memo(Controller);
