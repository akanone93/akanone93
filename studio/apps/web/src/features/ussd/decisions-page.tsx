// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { InstallationService, UssdService } from "@plux/api";
import { Button, Field, Input } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { DataTable } from "../../components/page.tsx";
import { pageSize, useRpc } from "../admin/use-admin.ts";
import { Frame, useChange, useUssdQuery } from "./parts.tsx";
import { proofName } from "./states.ts";
import { ussdMessages } from "./ussd.messages.ts";

/**
 * The proven short codes of every organisation, for the installation administrator to approve or refuse
 * (STU-140, USSD-012). The request names no organisation.
 */
export function ShortCodeDecisionsPage(): ReactElement {
  const m = ussdMessages(useLingui().i18n);
  const ussd = useRpc(UssdService);
  const installation = useRpc(InstallationService);
  const { run, error } = useChange();
  const [notes, setNotes] = useState<Record<string, string>>({});
  const codes = useUssdQuery(["awaiting"], () => ussd.listShortCodes({ orgId: "", page: { pageSize } }));
  const orgs = useUssdQuery(["organisations"], () => installation.listInstallationOrganizations({}));
  const nameOf = (id: string) => orgs.data?.organizations.find((o) => o.id === id)?.name ?? id;
  const decide = (shortCodeId: string, approve: boolean) =>
    run(() => ussd.decideShortCode({ shortCodeId, approve, note: notes[shortCodeId] ?? "" }));
  return (
    <Frame
      id="ussd-decisions"
      title={m.decisionsTitle}
      caption={m.decisionsCaption}
      loading={codes.isPending}
      error={codes.error}
      saveError={error}
    >
      <DataTable
        caption={m.decisionsTitle}
        heads={[m.colCode, m.colCountry, m.colOrganisation, m.colProof, m.noteField, m.colActions]}
        actions={true}
        empty={m.decisionsEmpty}
        rows={(codes.data?.shortCodes ?? []).map((c) => ({
          key: c.id,
          cells: [
            <span key="c" className="font-mono">
              {c.code}
            </span>,
            c.country,
            nameOf(c.orgId),
            proofName(m, c.proof),
            <Field key="n" label={m.noteField}>
              <Input value={notes[c.id] ?? ""} onChange={(e) => setNotes({ ...notes, [c.id]: e.target.value })} />
            </Field>,
            <div key="a" className="flex justify-end gap-2">
              <Button size="sm" onClick={() => void decide(c.id, true)}>
                {m.approve}
              </Button>
              <Button
                size="sm"
                variant="danger"
                disabled={(notes[c.id] ?? "").trim() === ""}
                onClick={() => void decide(c.id, false)}
              >
                {m.refuse}
              </Button>
            </div>,
          ],
        }))}
      />
    </Frame>
  );
}
