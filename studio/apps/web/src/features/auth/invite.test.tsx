// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { renderApp } from "../../test-harness.tsx";

afterEach(cleanup);

const fill = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

describe("[STU-002] accepting an invitation (P4)", () => {
  test("says what happens and the password's rule before anything is typed, then with which address to sign in", async () => {
    const invitation = { email: "grace@example.org", accepted: [] as string[] };
    const { router } = renderApp("/invite/token-1", { signedIn: false, invitation });
    const password = await screen.findByLabelText("Choose a password");
    expect(screen.getByText(/sign in with that password and the email address you were invited with/)).toBeTruthy();
    const rule = screen.getByText("At least 12 characters.");
    expect(password.getAttribute("aria-describedby")).toContain(rule.id);
    fill("Your name", "Grace");
    fill("Choose a password", "correct horse battery");
    fireEvent.click(screen.getByRole("button", { name: "Accept invitation" }));
    const done = await screen.findByRole("heading", { name: "Your account is ready" });
    expect(document.activeElement === done).toBe(true);
    expect(invitation.accepted).toEqual(["token-1:Grace:21"]);
    expect(screen.getByText("Sign in as grace@example.org with the password you just chose.")).toBeTruthy();
    fireEvent.click(screen.getByRole("link", { name: "Go to sign-in" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/signin"));
  });

  test("a refused invitation keeps the form and says why", async () => {
    renderApp("/invite/spent", { signedIn: false });
    await screen.findByLabelText("Choose a password");
    fill("Your name", "Grace");
    fill("Choose a password", "correct horse battery");
    fireEvent.click(screen.getByRole("button", { name: "Accept invitation" }));
    expect((await screen.findByRole("alert")).textContent).toContain("The invitation is invalid or has expired.");
    expect((screen.getByLabelText("Your name") as HTMLInputElement).value).toBe("Grace");
  });
});
