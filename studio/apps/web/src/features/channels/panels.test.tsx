// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { setupI18n } from "@lingui/core";
import { I18nProvider } from "@lingui/react";
import { fireEvent, render, screen } from "@testing-library/react";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import { NodeChannelPanel } from "./channel-panel.tsx";

const i18n = setupI18n({ locale: "en", messages: { en: await loadSourceCatalogue() } });

function show(node: Record<string, unknown>) {
  const changed = structuredClone(node);
  render(
    <I18nProvider i18n={i18n}>
      <NodeChannelPanel node={node} canEdit edit={(change) => change(changed)} />
    </I18nProvider>,
  );
  return changed;
}

describe("the channel section", () => {
  test("shows the class with its reason and hides on the channel [STU-137]", () => {
    const changed = show({ id: "n", type: "BarcodeScanner" });
    const card = screen.getByRole("region", { name: "USSD" });
    expect(card.textContent).toContain("Needs an alternative");
    expect(card.textContent).toContain("USSD has no camera");
    fireEvent.click(screen.getByRole("switch", { name: "Hide on USSD" }));
    expect(changed["channels"]).toEqual({ ussd: { hide: true } });
  });
});
