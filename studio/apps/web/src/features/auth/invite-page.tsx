// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { createClient } from "@connectrpc/connect";
import { useLingui } from "@lingui/react";
import { IdentityService } from "@plux/api";
import { Button, Field, Input } from "@plux/ui";
import { buttonVariants } from "@plux/ui/components/button";
import { useForm } from "@tanstack/react-form";
import { Link, useParams } from "@tanstack/react-router";
import { useState } from "react";
import { withReason } from "../../components/refusal.tsx";
import { useApp } from "../../lib/use-app.tsx";
import { PublicColumn } from "../shell/layouts.tsx";
import { authMessages } from "./auth.messages.ts";
import { inviteSchema } from "./auth.schema.ts";

function firstMessage(errors: readonly unknown[]): string | undefined {
  const first = errors[0];
  return typeof first === "object" && first !== null && "message" in first ? String(first.message) : undefined;
}

/** Moves the focus to the heading that replaces the form, so that a screen reader says what happened. */
const focusHeading = (heading: HTMLHeadingElement | null) => heading?.focus();

/**
 * P4: accept an invitation by choosing a name and a password. The page names neither the person nor the organisation
 * before that: only accepting tells the browser whose invitation it is. It then says which address to sign in with.
 */
export function InvitePage() {
  const { i18n } = useLingui();
  const m = authMessages(i18n);
  const { session } = useApp();
  const { token } = useParams({ strict: false }) as { token: string };
  const [failed, setFailed] = useState<unknown>(null);
  const [accepted, setAccepted] = useState<string>();
  const form = useForm({
    defaultValues: { displayName: "", password: "" },
    validators: { onChange: inviteSchema(m) },
    onSubmit: async ({ value }) => {
      setFailed(null);
      try {
        const { user } = await createClient(IdentityService, session.transport).acceptInvitation({
          invitation: token,
          ...value,
        });
        setAccepted(user?.email ?? "");
      } catch (error) {
        setFailed(error);
      }
    },
  });
  if (accepted !== undefined) {
    return (
      <PublicColumn>
        <section aria-labelledby="invite-title" className="flex flex-col items-start gap-6">
          <h1 id="invite-title" ref={focusHeading} tabIndex={-1} className="text-screen outline-none">
            {m.inviteDone}
          </h1>
          <p className="text-body text-muted-foreground">{m.inviteDoneText(accepted)}</p>
          <Link to="/signin" className={buttonVariants()}>
            {m.inviteSignIn}
          </Link>
        </section>
      </PublicColumn>
    );
  }
  return (
    <PublicColumn>
      <section aria-labelledby="invite-title" className="flex flex-col gap-6">
        <h1 id="invite-title" className="text-screen">
          {m.inviteTitle}
        </h1>
        <p className="text-body text-muted-foreground">{m.inviteIntro}</p>
        <form
          noValidate
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault();
            void form.handleSubmit();
          }}
        >
          <form.Field name="displayName">
            {(field) => (
              <Field label={m.displayName} error={firstMessage(field.state.meta.errors)}>
                <Input
                  value={field.state.value}
                  onChange={(e) => field.handleChange(e.target.value)}
                  onBlur={field.handleBlur}
                />
              </Field>
            )}
          </form.Field>
          <form.Field name="password">
            {(field) => (
              <Field label={m.newPassword} description={m.passwordRule} error={firstMessage(field.state.meta.errors)}>
                <Input
                  type="password"
                  autoComplete="new-password"
                  value={field.state.value}
                  onChange={(e) => field.handleChange(e.target.value)}
                  onBlur={field.handleBlur}
                />
              </Field>
            )}
          </form.Field>
          {failed !== null && (
            <p role="alert" className="text-body text-danger">
              {withReason(m.inviteFailed, failed)}
            </p>
          )}
          <Button type="submit" variant="primary">
            {m.accept}
          </Button>
        </form>
      </section>
    </PublicColumn>
  );
}
