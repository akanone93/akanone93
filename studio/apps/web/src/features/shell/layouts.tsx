// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useQuery } from "@connectrpc/connect-query";
import { PreferencesService } from "@plux/api";
import { Outlet } from "@tanstack/react-router";
import { type ReactNode, useMemo } from "react";
import { CommandsProvider, createRegistry } from "../../lib/commands/index.ts";
import { useCurrentUser } from "../../lib/use-current-user.ts";
import { useAppliedPreferences } from "../profile/use-applied-preferences.ts";
import { useRememberAppInPath } from "./use-current-app.ts";

/** Public pages (sign-in family): no shell, no organisation (R1). */
export function PublicLayout() {
  return (
    <div className="relative isolate min-h-screen overflow-hidden bg-app text-foreground">
      <Outlet />
    </div>
  );
}

/** The column of the smaller public pages: one deep-glass card in the middle of the screen. */
export function PublicColumn({ children }: { readonly children: ReactNode }) {
  return (
    <main className="mx-auto flex min-h-screen w-full max-w-auth-form flex-col justify-center px-6 py-12">
      <div className="glass-deep flex flex-col gap-6 rounded-2xl p-8">{children}</div>
    </main>
  );
}

const NO_COMMANDS = createRegistry([]);
const NO_PERMISSIONS: readonly string[] = [];

/**
 * Canvas layout: an empty shell until the first canvas page lands (L-7). It carries a command
 * scope with no shell commands of its own, so pages register theirs (undo and redo, F3).
 */
export function CanvasLayout() {
  // A canvas page can be the first one loaded: theme, density, language and direction apply here as in the shell (STU-012, STU-014).
  const prefs = useQuery(PreferencesService.method.getPreferences, {});
  useAppliedPreferences(prefs.data?.preferences);
  // The canvas's app becomes the organisation's remembered app, so the sidebar shows it on the next shell page (#202).
  useRememberAppInPath();
  // The page's commands are checked against the person's permissions in the canvas's organisation (GOV-002).
  const permissions = useCurrentUser().data?.permissions ?? NO_PERMISSIONS;
  const commands = useMemo(() => ({ registry: NO_COMMANDS, states: [], permissions }), [permissions]);
  return (
    <CommandsProvider value={commands}>
      <main className="h-screen w-screen">
        <Outlet />
      </main>
    </CommandsProvider>
  );
}

/** Page layout for app pages: an empty shell until the first app page lands (L-7). */
export function PageLayout() {
  return (
    <div className="flex flex-col gap-6 p-6">
      <Outlet />
    </div>
  );
}
