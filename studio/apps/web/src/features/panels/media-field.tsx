// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Icon, Tooltip } from "@plux/ui";
import { Popover, PopoverContent, PopoverTrigger } from "@plux/ui/components/popover";
import { useQueryClient } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";
import { type ReactElement, useState } from "react";
import { UploadNewAsset } from "../assets/upload-new.tsx";
import { type AssetFile, assetUrl, playableAssets } from "../plugin-canvas/dynamic-assets.ts";
import { projectDocumentsKey } from "../plugin-canvas/use-plugin-documents.ts";
import { styleMessages } from "./style.messages.ts";
import "./image-field.css";

type Documents = readonly { readonly kind: string; readonly content: Uint8Array }[];

/** The endings of the files stored as each media type: a system may know none of the types of Lottie and Rive files. */
const ENDINGS: Readonly<Record<string, string>> = {
  "video/mp4": ".mp4,.m4v",
  "audio/mpeg": ".mp3",
  "audio/mp4": ".m4a,.mp4",
  "application/lottie+zip": ".lottie,.json",
  "application/riv": ".riv",
};

/**
 * The asset picker beside a media widget's `url` (AST-005), as an image property has one: the app's files of the media
 * types (`kinds`) the widget plays, and an upload. It gives the chosen file's key, which the page names as
 * `asset:<key>` and the plugin lists in `dynamicAssets`.
 */
export function MediaFilePicker({
  name,
  value,
  kinds,
  documents,
  readOnly,
  onPick,
}: {
  readonly name: string;
  readonly value: unknown;
  readonly kinds: readonly string[];
  /** The app's documents, with the asset index that gives each file its key. */
  readonly documents: Documents;
  readonly readOnly: boolean;
  readonly onPick: (key: string) => void;
}): ReactElement {
  const m = styleMessages(useLingui().i18n);
  const queries = useQueryClient();
  const { app } = useParams({ strict: false }) as { app?: string };
  const [open, setOpen] = useState(false);
  const [refused, setRefused] = useState(false);
  const files = playableAssets(documents, kinds);
  const pick = (file: AssetFile) => {
    onPick(file.key);
    setOpen(false);
  };
  // The server gives an uploaded file its key and its type, so the app's documents are read again to know them.
  const uploaded = async (appId: string, id: string) => {
    await queries.invalidateQueries({ queryKey: projectDocumentsKey(appId) });
    const now = queries.getQueryData<Documents>(projectDocumentsKey(appId)) ?? [];
    const file = playableAssets(now, kinds).find((f) => f.id === id);
    setRefused(file === undefined);
    if (file !== undefined) {
      pick(file);
    }
  };
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        setRefused(false);
      }}
    >
      <Tooltip content={m.pickFile(name)}>
        <PopoverTrigger
          disabled={readOnly}
          render={
            <button type="button" className="prop-mode" aria-label={m.pickFile(name)}>
              <Icon name="film" size="pill" />
            </button>
          }
        />
      </Tooltip>
      <PopoverContent align="end" className="color-popover icon-popover">
        {files.length === 0 ? (
          <p className="color-popover-title">{m.fileEmpty}</p>
        ) : (
          <ul className="media-list">
            {files.map((f) => (
              <li key={f.id}>
                <button
                  type="button"
                  className="media-choice"
                  aria-pressed={value === assetUrl(f.key)}
                  onClick={() => pick(f)}
                >
                  <Icon name={f.mediaType.startsWith("audio/") ? "music" : "film"} size="pill" />
                  <span className="min-w-0 flex-1 truncate" dir="ltr">
                    {f.file}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
        {app !== undefined && (
          <UploadNewAsset
            appId={app}
            accept={kinds.map((k) => ENDINGS[k] ?? k).join(",")}
            onUploaded={(id) => void uploaded(app, id)}
          />
        )}
        {refused && (
          <p role="alert" className="text-caption text-danger">
            {m.fileRefused}
          </p>
        )}
      </PopoverContent>
    </Popover>
  );
}
