// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { Asset } from "@plux/api";
import { Button, Field, Icon, Select } from "@plux/ui";
import { type ReactElement, useRef } from "react";
import { StoredImage } from "../../components/stored-image.tsx";
import { assetsMessages } from "./assets.messages.ts";
import "./asset-details.css";

/** How devices get the asset (AST-005): the choice, or for video and audio the one way they have. */
interface DeliveryShown {
  readonly value: "bundled" | "onDemand";
  readonly fixed: boolean;
  readonly onChange?: (delivery: "bundled" | "onDemand") => void;
}

/**
 * An asset's details in the Assets tab (PC-36, AST-001): its preview, type, pixels, bytes, content hash, processing and
 * variants, the server's findings, its delivery (AST-005), and its uses in this plugin — select them on the canvas, or
 * replace the file they show.
 */
export function AssetDetails(p: {
  readonly asset: Asset;
  readonly thumb: string | undefined;
  readonly size: string;
  readonly uses: number;
  /** How many of the uses are widgets, which can be selected; a key the plugin lists is a use without one. */
  readonly widgets: number;
  /** Whether a use names the asset by its key, which moves to the file that replaces it. */
  readonly byKey: boolean;
  readonly canReplace: boolean;
  readonly busy: boolean;
  readonly note: string | undefined;
  readonly delivery?: DeliveryShown | undefined;
  readonly onClose: () => void;
  readonly onSelectUses: () => void;
  readonly onReplace: (file: File) => void;
}): ReactElement {
  const m = assetsMessages(useLingui().i18n);
  const input = useRef<HTMLInputElement>(null);
  const a = p.asset;
  const variants = a.variants
    .map((v) => `${v.kind}${v.density > 0 ? ` @${v.density}x` : ""}${v.width > 0 ? ` ${v.width}×${v.height}` : ""}`)
    .join(" · ");
  return (
    <section className="asset-details" aria-label={m.details(a.name)}>
      <header className="asset-details-head">
        <span className="truncate font-mono text-xs" dir="ltr">
          {a.name}
        </span>
        <button type="button" className="asset-details-close" aria-label={m.close} onClick={p.onClose}>
          <Icon name="x" size="pill" />
        </button>
      </header>
      <span className="asset-details-preview" aria-hidden="true">
        {p.thumb === undefined ? (
          <Icon name="image" />
        ) : (
          <StoredImage url={p.thumb} alt="" placeholder={<Icon name="image" />} />
        )}
      </span>
      <dl className="asset-details-facts">
        <dt>{a.mediaType}</dt>
        <dd>{p.size}</dd>
        {a.width > 0 && (
          <>
            <dt>{m.pixels(a.width, a.height)}</dt>
            <dd>{m.processing(a.processing)}</dd>
          </>
        )}
        {a.sha256 !== "" && (
          <>
            <dt>{m.hash}</dt>
            <dd className="font-mono" title={a.sha256} dir="ltr">
              {a.sha256.slice(0, 12)}
            </dd>
          </>
        )}
        {variants !== "" && (
          <>
            <dt>{m.variants}</dt>
            <dd dir="ltr">{variants}</dd>
          </>
        )}
      </dl>
      {p.delivery !== undefined && (
        <div className="asset-details-delivery">
          {p.delivery.fixed ? (
            <p className="asset-details-hint">{m.deliveryAlways}</p>
          ) : (
            <>
              <Field label={m.delivery}>
                <Select
                  label={m.delivery}
                  options={(["bundled", "onDemand"] as const).map((d) => ({ value: d, label: m.deliveryOption(d) }))}
                  value={p.delivery.value}
                  onValueChange={(v) => p.delivery?.onChange?.(v === "onDemand" ? "onDemand" : "bundled")}
                />
              </Field>
              <p className="asset-details-hint">{m.deliveryHint}</p>
            </>
          )}
        </div>
      )}
      {a.diagnostics.length > 0 && (
        <ul className="asset-details-findings">
          {a.diagnostics.map((d) => (
            <li key={`${d.code}:${d.message}`}>
              <Icon name="warning" size="pill" />
              {d.message}
            </li>
          ))}
        </ul>
      )}
      <div className="asset-details-actions">
        <span className="asset-uses" data-unused={p.uses === 0 || undefined}>
          {p.uses === 0 ? m.unused : m.uses(p.uses)}
        </span>
        {p.widgets > 0 && (
          <Button size="sm" variant="secondary" onClick={p.onSelectUses}>
            <Icon name="crosshair" size="pill" />
            {m.selectUses}
          </Button>
        )}
        {p.canReplace && (
          <>
            <Button size="sm" variant="secondary" disabled={p.busy} onClick={() => input.current?.click()}>
              <Icon name="arrow-clockwise" size="pill" />
              {m.replace}
            </Button>
            <input
              ref={input}
              type="file"
              hidden
              aria-label={m.replace}
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file !== undefined) {
                  p.onReplace(file);
                }
                e.target.value = "";
              }}
            />
          </>
        )}
      </div>
      {(p.canReplace || p.note !== undefined) && (
        <p className="asset-details-hint">{p.note ?? (p.byKey ? m.replaceKeyHint : m.replaceHint)}</p>
      )}
    </section>
  );
}
