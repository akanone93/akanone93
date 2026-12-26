// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { GovernanceService, IdentityService, OrgService } from "@plux/api";
import { Button } from "@plux/ui";
import { buttonVariants } from "@plux/ui/components/button";
import { Link, useParams, useRouter } from "@tanstack/react-router";
import { type ReactElement, useState } from "react";
import { TypeConfirmDialog } from "../../components/dialogs/index.ts";
import { adminMessages } from "./admin.messages.ts";
import { GrantsSection, RestrictionsSection } from "./grants.tsx";
import { CreateForm, Frame, fmt, SecretPanel, Table } from "./parts.tsx";
import { pageSize, useAdminQuery, useCan, useOrgId, useRpc, useRun } from "./use-admin.ts";

/** O16: members and invitations; an invitation link is shown once and kept nowhere (STU-116). */
export function MembersPage(): ReactElement {
  const m = adminMessages(useLingui().i18n);
  const organizationId = useOrgId();
  const org = (useParams({ strict: false }) as { org?: string }).org ?? "";
  const orgApi = useRpc(OrgService);
  const governance = useRpc(GovernanceService);
  const router = useRouter();
  const can = useCan("members.manage");
  const { run, failed, error: saveError } = useRun();
  const [invitation, setInvitation] = useState<string>();
  const [removing, setRemoving] = useState<string>();
  const [existing, setExisting] = useState<{ readonly userId: string; readonly email: string }>();
  const members = useAdminQuery(["members", organizationId], () =>
    orgApi.listMembers({ organizationId, page: { pageSize } }),
  );
  const roles = useAdminQuery(["roles"], () => governance.listRoles({ page: { pageSize } }));
  const roleOptions = (roles.data?.roles ?? []).map((r) => ({ value: r.key, label: r.name }));
  // A role is shown by its name (a predefined role's title, build log row 312), its key until the roles load.
  const roleName = (key: string) => roles.data?.roles.find((r) => r.key === key)?.name || key;
  // Inviting an address that is already a member would replace their role on the server, so the form asks the server
  // for the whole list first: the member may be beyond the page on screen.
  const memberWith = async (email: string) => {
    const wanted = email.trim().toLowerCase();
    let pageToken = "";
    do {
      const res = await orgApi.listMembers({ organizationId, page: { pageSize, pageToken } });
      const found = res.members.find((x) => x.email.toLowerCase() === wanted);
      if (found !== undefined) {
        return found;
      }
      pageToken = res.page?.nextPageToken ?? "";
    } while (pageToken !== "");
    return undefined;
  };
  return (
    <Frame
      id="admin-members"
      title={m.membersTitle}
      caption={m.membersCaption}
      loading={members.isPending}
      failed={members.isError}
      error={members.error}
      saveFailed={failed}
      saveError={saveError}
    >
      <Table
        caption={m.membersTitle}
        heads={[m.colName, m.colEmail, m.colRole, m.colAdded, ""]}
        empty={m.nothing}
        rows={(members.data?.members ?? []).map((x) => ({
          key: x.userId,
          cells: [
            <Link key="n" to="/o/$org/admin/members/$userId" params={{ org, userId: x.userId }}>
              {x.displayName === "" ? x.userId : x.displayName}
            </Link>,
            x.email,
            roleName(x.role),
            fmt(x.addedAt, m.never),
            <Button key="r" variant="danger" size="sm" disabled={!can} onClick={() => setRemoving(x.userId)}>
              {m.removeMember}
            </Button>,
          ],
        }))}
      />
      <CreateForm
        fields={[
          { name: "email", label: m.inviteEmail, required: true },
          {
            name: "role",
            label: m.grantRole,
            options: roleOptions,
            placeholder: m.chooseRole,
            missing: m.chooseRole,
          },
        ]}
        submit={m.invite}
        disabled={!can || roleOptions.length === 0}
        deniedReason={m.noPermission}
        onSubmit={async (v) => {
          let link = "";
          let taken: { userId: string; email: string } | undefined;
          setExisting(undefined);
          const ok = await run(async () => {
            taken = await memberWith(v("email"));
            if (taken === undefined) {
              link = (await orgApi.addMember({ organizationId, email: v("email"), role: v("role") })).invitation;
            }
          });
          setExisting(taken);
          setInvitation(ok && link !== "" ? link : undefined);
          return ok && taken === undefined;
        }}
        notice={
          existing === undefined ? undefined : (
            <p role="alert" className="text-body">
              {m.alreadyMember(existing.email)}{" "}
              <Link
                to="/o/$org/admin/members/$userId"
                params={{ org, userId: existing.userId }}
                className="font-medium text-(--link) underline underline-offset-4"
              >
                {m.openMember}
              </Link>
            </p>
          )
        }
      />
      {invitation !== undefined && (
        <SecretPanel
          heading={m.inviteLink}
          note={m.inviteNote}
          secret={new URL(
            router.buildLocation({ to: "/invite/$token", params: { token: invitation } }).href,
            window.location.origin,
          ).toString()}
          copy={{ label: m.copyLink, done: m.linkCopied }}
          dismiss={m.dismiss}
          onDismiss={() => setInvitation(undefined)}
        />
      )}
      <TypeConfirmDialog
        open={removing !== undefined}
        onOpenChange={(open) => !open && setRemoving(undefined)}
        phrase={members.data?.members.find((x) => x.userId === removing)?.email || (removing ?? "")}
        description={m.removeMemberDesc}
        onConfirm={() => {
          const userId = removing ?? "";
          setRemoving(undefined);
          run(() => orgApi.removeMember({ organizationId, userId }));
        }}
      />
    </Frame>
  );
}

/** O17: one member's grants, restrictions and sessions, with a way into "explain access" (F14, GOV-005). */
export function MemberPage(): ReactElement {
  const m = adminMessages(useLingui().i18n);
  const { org = "", userId = "" } = useParams({ strict: false }) as { org?: string; userId?: string };
  const organizationId = useOrgId();
  const orgApi = useRpc(OrgService);
  const identity = useRpc(IdentityService);
  const can = useCan("sessions.manage");
  const { run, failed, error: saveError } = useRun();
  const members = useAdminQuery(["members", organizationId], () =>
    orgApi.listMembers({ organizationId, page: { pageSize } }),
  );
  const sessions = useAdminQuery(["sessions", organizationId], () =>
    identity.listSessions({ organizationId, page: { pageSize } }),
  );
  const member = members.data?.members.find((x) => x.userId === userId);
  return (
    <Frame
      id="admin-member"
      title={member?.displayName || member?.email || m.memberTitle}
      loading={members.isPending}
      failed={members.isError}
      error={members.error}
      saveFailed={failed}
      saveError={saveError}
    >
      <Link
        to="/o/$org/admin/access"
        params={{ org }}
        search={{ user: userId }}
        className={buttonVariants({ variant: "outline", size: "sm", className: "self-start" })}
      >
        {m.explainLink}
      </Link>
      <GrantsSection userId={userId} />
      <RestrictionsSection subjectId={userId} />
      <h2 className="text-label font-medium">{m.sessionsHeading}</h2>
      <Table
        caption={m.sessionsHeading}
        heads={[m.colClient, m.colSeen, m.colNetwork, ""]}
        empty={m.nothing}
        rows={(sessions.data?.sessions ?? [])
          .filter((s) => s.userId === userId)
          .map((s) => ({
            key: s.id,
            cells: [
              s.clientKind,
              fmt(s.lastSeenAt, m.never),
              s.ipPrefix,
              <Button
                key="r"
                variant="danger"
                size="sm"
                disabled={!can}
                onClick={() => run(() => identity.revokeSession({ id: s.id }))}
              >
                {m.revoke}
              </Button>,
            ],
          }))}
      />
    </Frame>
  );
}
