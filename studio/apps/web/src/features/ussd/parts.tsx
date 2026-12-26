// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Alert, AlertDescription, AlertTitle } from "@plux/ui/components/alert";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "@tanstack/react-router";
import { type ReactElement, type ReactNode, useState } from "react";
import { PageFrame } from "../../components/page.tsx";
import { ussdMessages } from "./ussd.messages.ts";
import "./ussd.css";

/** The heading, loading, failure and save-failure states shared by the text channel pages. */
export function Frame({
  id,
  title,
  caption,
  loading = false,
  error,
  saveError,
  children,
}: {
  readonly id: string;
  readonly title: string;
  readonly caption: string;
  readonly loading?: boolean;
  /** The first failed read's error; null or undefined when every read worked. */
  readonly error?: unknown;
  /** The refused change, whose code and reason are shown. */
  readonly saveError?: unknown;
  readonly children: ReactNode;
}): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const failed = error !== null && error !== undefined;
  return (
    <PageFrame
      id={id}
      title={title}
      caption={caption}
      loading={loading}
      failed={failed}
      error={error}
      saveFailed={saveError !== null && saveError !== undefined}
      saveError={saveError}
      labels={m}
    >
      {children}
    </PageFrame>
  );
}

/** A read of the text channel area; every key starts with `ussd` so one change refreshes them all. */
export function useUssdQuery<T>(key: readonly unknown[], read: () => Promise<T>, enabled = true) {
  return useQuery({ queryKey: ["ussd", ...key], queryFn: read, enabled });
}

/** Runs one change and refreshes the area's reads; `error` is the refusal of the last change, or null. */
export function useChange() {
  const queryClient = useQueryClient();
  const [error, setError] = useState<unknown>(null);
  const run = async (change: () => Promise<unknown>): Promise<boolean> => {
    try {
      await change();
      setError(null);
      await queryClient.invalidateQueries({ queryKey: ["ussd"] });
      return true;
    } catch (e) {
      setError(e);
      return false;
    }
  };
  return { run, error, clear: () => setError(null) };
}

export type Run = ReturnType<typeof useChange>["run"];

/** A change that waits for an approval: it says so and links to the request (USSD-010). */
export function PendingApproval({ request }: { readonly request: string }): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const org = (useParams({ strict: false }) as { org?: string }).org ?? "";
  return (
    <Alert role="status">
      <AlertTitle>{m.pendingTitle}</AlertTitle>
      <AlertDescription>
        {m.pendingBody}{" "}
        <Link to="/o/$org/approvals/$requestId" params={{ org, requestId: request } as never} className="underline">
          {m.pendingOpen}
        </Link>
      </AlertDescription>
    </Alert>
  );
}
