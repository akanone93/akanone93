// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Dialog } from "@plux/ui";
import { ToggleGroup, ToggleGroupItem } from "@plux/ui/components/toggle-group";
import { useRouteContext } from "@tanstack/react-router";
import { type ReactElement, Suspense, useCallback, useMemo, useState } from "react";
import { SheetEmpty, SheetLayout, SheetNavHead } from "../../components/editor-sheet.tsx";
import { useMessages } from "../../lib/steady.ts";
import type { RouterContext } from "../../router.tsx";
import { useEditSession } from "../editor/editor-provider.tsx";
import type { JsonValue } from "../editor/json-patch.ts";
import { MonacoView } from "../json-editor/lazy-view.tsx";
import { useAppSession } from "../localisation/index.ts";
import { useDeviceFonts } from "../plugin-canvas/device-fonts.ts";
import { useHostFonts } from "../plugin-canvas/host-fonts.ts";
import { messagesFor, titledScreens } from "../plugin-canvas/look.ts";
import { placeModel } from "../plugin-canvas/place-model.ts";
import { useScriptFonts } from "../plugin-canvas/script-fonts.ts";
import { useSessionDocs } from "../plugin-canvas/session-docs.ts";
import { browserSurface } from "../plugin-canvas/surface.ts";
import { useAppDocuments, usePluginDocuments } from "../plugin-canvas/use-plugin-documents.ts";
import { usePreviewScene } from "../plugin-canvas/use-preview-scene.ts";
import type { PreviewRender } from "../preview/switches.ts";
import { type AiMessages, aiMessages } from "./ai.messages.ts";
import type { Shown } from "./assistant.ts";
import { useAssistantState, withProposed } from "./assistant-provider.tsx";
import { type ChangeMark, type Documents, marksOf, nameOf, pageIdOf, touched } from "./model.ts";
import { type Picture, type ScreenVersion, useScreenPictures } from "./screen-pictures.ts";
import "./ai.css";

export interface ComparisonProps {
  readonly appId: string;
  readonly pluginId: string;
  /** How the canvas previews the screens: device, theme, locale. */
  readonly look: PreviewRender;
  readonly onClose: () => void;
}

const pretty = (content: JsonValue | null | undefined): string =>
  content === null || content === undefined ? "" : `${JSON.stringify(content, null, 2)}\n`;

/** The width each version is drawn at, in the screen's own pixels times this. */
const SHARPNESS = 2;

/** The plugin's and the project's documents with `contents` in place, as one version of the plugin reads them. */
function useVersion(props: ComparisonProps, contents: Documents) {
  const { appId, pluginId } = props;
  const plugin = usePluginDocuments(appId, pluginId).data;
  const app = useAppDocuments(appId).data;
  const held = useSessionDocs(useEditSession());
  const appHeld = useSessionDocs(useAppSession()?.session);
  return useMemo(() => {
    const draft = (docs: typeof held): Documents =>
      Object.fromEntries(Object.entries(docs).map(([path, d]) => [path, d.content]));
    return {
      plugin: withProposed(withProposed(plugin ?? [], draft(held), pluginId), contents, pluginId),
      app: withProposed(withProposed(app ?? [], draft(appHeld), undefined), contents, undefined),
    };
  }, [plugin, app, held, appHeld, contents, pluginId]);
}

/** One version of the page `id`, drawn as the canvas draws it; none when the page is not in it. */
function useDrawn(
  props: ComparisonProps,
  side: Shown,
  contents: Documents,
  id: string | undefined,
): ScreenVersion | undefined {
  const { look } = props;
  const docs = useVersion(props, contents);
  const screens = useMemo(() => {
    const all = titledScreens(placeModel(docs.plugin), messagesFor([...docs.app, ...docs.plugin], look));
    const page = all.find((s) => s.id === id);
    // A dialog or a sheet is drawn over the page that opens it.
    return page === undefined ? [] : [page, ...all.filter((s) => s.id === page.opener)];
  }, [docs, look, id]);
  const { shown, styled } = usePreviewScene(screens, docs.app, docs.plugin, look);
  const [screen] = shown;
  return useMemo(() => (screen === undefined ? undefined : { side, screen, style: styled }), [side, screen, styled]);
}

/** A drawn version with the changed widgets marked on it. */
function Version(props: {
  readonly title: string;
  readonly alt: string;
  readonly picture: Picture | undefined;
  /** Said in place of the picture of a screen that is not in this version. */
  readonly absent: string | undefined;
  readonly marks: ReadonlyMap<string, ChangeMark>;
  readonly m: AiMessages;
}): ReactElement {
  const { picture, m } = props;
  return (
    <figure className="ai-version">
      <figcaption>{props.title}</figcaption>
      {props.absent !== undefined ? (
        <p className="ai-version-absent">{props.absent}</p>
      ) : picture === undefined ? (
        <span className="ai-version-pending" role="status">
          {m.comparison.loading}
        </span>
      ) : (
        <div className="ai-picture" style={{ inlineSize: picture.width }}>
          <img src={picture.url} width={picture.width} height={picture.height} alt={props.alt} draggable={false} />
          {[...picture.marks].map(([id, b]) => {
            const mark = props.marks.get(id);
            return mark === undefined ? null : (
              <span
                key={id}
                className="ai-picture-mark"
                data-kind={mark}
                aria-hidden="true"
                style={{
                  inset: `${b.t * 100}% ${(1 - b.r) * 100}% ${(1 - b.b) * 100}% ${b.l * 100}%`,
                }}
              />
            );
          })}
        </div>
      )}
    </figure>
  );
}

/** The screen of `page` before and after, side by side in one scroller, so both stay at the same height. */
function Pictures(props: ComparisonProps & { readonly page: string; readonly m: AiMessages }): ReactElement {
  const { appId, page, m } = props;
  const { createSurface = browserSurface } = useRouteContext({ strict: false }) as Pick<RouterContext, "createSurface">;
  const [hostFonts, deviceFonts, scriptFonts] = [useHostFonts(appId), useDeviceFonts(appId), useScriptFonts(appId)];
  const before = useAssistantState((s) => s.before);
  const after = useAssistantState((s) => s.documents);
  const proposal = useAssistantState((s) => s.proposal);
  const chosen = useAssistantState((s) => s.chosen);
  const [was, is] = [useDrawn(props, "before", before, page), useDrawn(props, "after", after, page)];
  const versions = useMemo(() => [was, is].filter((v) => v !== undefined), [was, is]);
  const marks = useMemo(() => {
    const root = (id: string) => [is, was].find((v) => v?.screen.id === id)?.screen.root?.id;
    return marksOf(proposal?.changes ?? [], chosen, root);
  }, [proposal, chosen, was, is]);
  const marked = useMemo(() => [...marks.keys()], [marks]);
  const surface = useCallback(
    () =>
      createSurface(document.createElement("canvas"), {
        width: 1,
        height: 1,
        dpr: 1,
        present: "direct",
        hostFonts,
        deviceFonts,
        scriptFonts,
      }),
    [createSurface, hostFonts, deviceFonts, scriptFonts],
  );
  const pictures = useScreenPictures(appId, versions, marked, props.look.device.width * SHARPNESS, surface);
  const title = (is ?? was)?.screen.title ?? page;
  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: a scrolling region must be reachable by keyboard.
    <section className="ai-versions" aria-label={title} tabIndex={0}>
      <Version
        title={m.before}
        alt={m.comparison.picture(title, m.before)}
        picture={pictures.get("before")}
        absent={was === undefined ? m.comparison.absent : undefined}
        marks={marks}
        m={m}
      />
      <Version
        title={m.after}
        alt={m.comparison.picture(title, m.after)}
        picture={pictures.get("after")}
        absent={undefined}
        marks={marks}
        m={m}
      />
    </section>
  );
}

/**
 * The proposal beside the draft (AI-005): each document it changes, a screen as drawn before and after with its changes
 * marked, or any of them as JSON. It shows what the chosen changes give.
 */
export default function Comparison(props: ComparisonProps): ReactElement {
  const m = useMessages(aiMessages);
  const before = useAssistantState((s) => s.before);
  const after = useAssistantState((s) => s.documents);
  const paths = useMemo(() => touched(after, before), [after, before]);
  const [picked, setPicked] = useState("");
  const [view, setView] = useState<"pictures" | "json">("pictures");
  const path = paths.includes(picked) ? picked : paths[0];
  const page = path === undefined ? undefined : pageIdOf(after[path] ?? before[path]);
  const shown = page === undefined ? "json" : view;
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) {
          props.onClose();
        }
      }}
      size="full"
      title={m.comparison.title}
      labels={{ close: m.comparison.close }}
      icon="sparkle"
      flush
      headerActions={
        page !== undefined && (
          <ToggleGroup
            aria-label={m.comparison.view}
            variant="outline"
            size="sm"
            spacing={0}
            value={[view]}
            onValueChange={(v) => {
              if (v[0] === "pictures" || v[0] === "json") {
                setView(v[0]);
              }
            }}
          >
            <ToggleGroupItem value="pictures">{m.comparison.pictures}</ToggleGroupItem>
            <ToggleGroupItem value="json">{m.comparison.json}</ToggleGroupItem>
          </ToggleGroup>
        )
      }
    >
      <SheetLayout
        nav={
          <nav aria-label={m.comparison.documents} className="flex flex-col gap-1">
            <SheetNavHead title={m.comparison.documents} count={paths.length} />
            {paths.map((p) => (
              <button
                key={p}
                type="button"
                className="ai-document"
                aria-current={p === path || undefined}
                onClick={() => setPicked(p)}
              >
                <span className="truncate">{nameOf(after[p] ?? before[p]) ?? p}</span>
                <span className="truncate font-mono text-tag text-muted-foreground">{p}</span>
              </button>
            ))}
          </nav>
        }
      >
        {path === undefined ? (
          <SheetEmpty icon="sparkle" title={m.comparison.nothing} />
        ) : shown === "pictures" && page !== undefined ? (
          <Pictures {...props} page={page} m={m} />
        ) : (
          <div className="sheet-code">
            <Suspense fallback={<p className="text-body text-muted-foreground">{m.comparison.loading}</p>}>
              <MonacoView
                value={pretty(after[path])}
                baseline={pretty(before[path])}
                diff
                readOnly
                label={m.comparison.diff}
                markers={[]}
                onChange={() => undefined}
              />
            </Suspense>
          </div>
        )}
      </SheetLayout>
    </Dialog>
  );
}
