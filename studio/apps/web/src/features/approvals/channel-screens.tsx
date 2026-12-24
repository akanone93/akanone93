// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Badge } from "@plux/ui/components/badge";
import type { ReactElement } from "react";
import { z } from "zod";
import { approvalsMessages } from "./approvals.messages.ts";

/** The kind of the report with the screens of a release on the text channels (CHN-029). */
export const CHANNELS_REPORT = "channels";

const screenSchema = z.object({
  text: z.string(),
  encoding: z.string(),
  characters: z.number(),
  allowed: z.number(),
  changed: z.boolean().default(false),
});
const pageSchema = z.object({
  plugin: z.string(),
  page: z.string(),
  change: z.enum(["same", "added", "removed", "changed"]),
  before: z.array(screenSchema),
  after: z.array(screenSchema),
});
const reportSchema = z.array(
  z.object({
    channel: z.string(),
    pages: z.array(pageSchema),
    truncated: z.boolean().default(false),
    problem: z.string().default(""),
  }),
);

type ComparedScreen = z.infer<typeof screenSchema>;
type PageDiff = z.infer<typeof pageSchema>;
export type ChannelReport = z.infer<typeof reportSchema>;

/** Reads the report; undefined for a shape this Studio does not know, which is then shown as text. */
export function readChannels(content: Uint8Array): ChannelReport | undefined {
  try {
    return reportSchema.safeParse(JSON.parse(new TextDecoder().decode(content))).data;
  } catch {
    return undefined;
  }
}

/** The screens of one version, in the order a person reaches them. A changed one says so in words. */
function Version({ title, screens }: { readonly title: string; readonly screens: readonly ComparedScreen[] }) {
  const m = approvalsMessages(useLingui().i18n);
  return (
    <section aria-label={title} className="flex min-w-0 flex-1 flex-col gap-2">
      <h4 className="text-caption text-muted-foreground">{title}</h4>
      {screens.length === 0 ? (
        <p className="text-body text-muted-foreground">{m.noScreens}</p>
      ) : (
        <ul className="flex flex-col gap-2">
          {screens.map((s) => (
            <li key={s.text} className="flex flex-col gap-1 rounded-md border bg-raised p-3" data-changed={s.changed}>
              {s.changed && (
                <span>
                  <Badge variant="secondary">{m.changeChanged}</Badge>
                </span>
              )}
              <p dir="auto" className="whitespace-pre-wrap break-words text-body">
                {s.text}
              </p>
              <span className={s.characters > s.allowed ? "text-caption text-danger" : "text-caption"}>
                {m.screenRoom(s.characters, s.allowed)}
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function PageScreens({ page }: { readonly page: PageDiff }) {
  const m = approvalsMessages(useLingui().i18n);
  const words = { same: m.changeNone, added: m.changeAdded, removed: m.changeRemoved, changed: m.changeChanged };
  const name = page.page === "" ? m.channelMenu : `${page.plugin}/${page.page}`;
  return (
    // What changed is open; the rest is there for whoever wants the whole flow.
    <details open={page.change !== "same"} className="flex flex-col gap-2">
      <summary className="text-body">
        {name} <Badge variant={page.change === "same" ? "outline" : "secondary"}>{words[page.change]}</Badge>
      </summary>
      <div className="flex flex-col gap-4 pt-2 md:flex-row">
        <Version title={m.versionNow} screens={page.before} />
        <Version title={m.versionNew} screens={page.after} />
      </div>
    </details>
  );
}

/**
 * The screens of a release on each text channel (CHN-029, STU-149): what a person reaches from the home menu, in the
 * release people have now and in the new one, side by side with what changed.
 */
export function ChannelScreens({ report }: { readonly report: ChannelReport }): ReactElement {
  const m = approvalsMessages(useLingui().i18n);
  return (
    <>
      {report.map((c) => (
        <section key={c.channel} aria-label={m.channelHeading(c.channel.toUpperCase())} className="flex flex-col gap-3">
          <h2 className="text-section">{m.channelHeading(c.channel.toUpperCase())}</h2>
          {c.problem !== "" && <p className="text-body">{m.channelProblem(c.problem)}</p>}
          {c.truncated && <p className="text-body text-muted-foreground">{m.channelTruncated}</p>}
          {c.pages.map((p) => (
            <PageScreens key={`${p.plugin}/${p.page}`} page={p} />
          ))}
        </section>
      ))}
    </>
  );
}
