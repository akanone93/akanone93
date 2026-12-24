// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { Code, ConnectError } from "@connectrpc/connect";
import { setupI18n } from "@lingui/core";
import { I18nProvider } from "@lingui/react";
import {
  type SimulatedScreen,
  SimulatedScreenKind,
  SimulatedScreenSchema,
  SimulateEndResponseSchema,
  SimulateStartResponseSchema,
  SimulateStepResponseSchema,
} from "@plux/api";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { loadCatalogue, orgA, renderApp } from "../../test-harness.tsx";
import { BudgetMeter } from "./screen-facts.tsx";
import { SimulatorPanel } from "./simulator-panel.tsx";
import type { SimulatorClient } from "./use-simulator.ts";

afterEach(cleanup);

type Screen = Parameters<typeof create<typeof SimulatedScreenSchema>>[1];

const show = (init: Screen): SimulatedScreen =>
  create(SimulatedScreenSchema, { encoding: "gsm7", charactersAllowed: 182, ...init });

const menu = show({
  text: "Abay Bank\n1. My money",
  kind: SimulatedScreenKind.CHOICE,
  characters: 22,
});
const page = show({
  text: "You have Birr 100\n1. Send",
  kind: SimulatedScreenKind.CHOICE,
  characters: 25,
  backReply: "0",
  homeReply: "00",
  pluginKey: "wallet",
  pageKey: "balance",
  leftOut: [
    { nodeId: "qr", element: "QrCodeView", reason: "blocked", detail: "USSD cannot show an image." },
    { nodeId: "far", element: "Icon", reason: "silent" },
  ],
  problems: ["PLX-4510"],
});
const pin = show({ text: "Pay now?\nPIN", kind: SimulatedScreenKind.SECRET, characters: 12, backReply: "0" });
const last = show({ text: "It was sent", kind: SimulatedScreenKind.END, characters: 11 });

/** A server that answers each step with the next screen and notes what it was sent. */
function server(screens: readonly SimulatedScreen[], fail?: (reply: string) => ConnectError | undefined) {
  const sent: unknown[] = [];
  let at = 0;
  const client: SimulatorClient = {
    simulateStart: async (req) => {
      sent.push({ dial: req.dial, profile: req.profile, locale: req.locale, environment: req.environmentId });
      at = 0;
      return create(SimulateStartResponseSchema, { sessionId: "s1", ...(screens[0] && { screen: screens[0] }) });
    },
    simulateStep: async (req) => {
      sent.push({ reply: req.reply, session: req.sessionId });
      const error = fail?.(req.reply ?? "");
      if (error !== undefined) {
        throw error;
      }
      at += 1;
      return create(SimulateStepResponseSchema, screens[at] === undefined ? {} : { screen: screens[at] as never });
    },
    simulateEnd: async (req) => {
      sent.push({ end: req.sessionId });
      return create(SimulateEndResponseSchema);
    },
  };
  return { client, sent };
}

function open(client: SimulatorClient, locale: "en" | "de" | "ar" = "en") {
  const selected: string[] = [];
  const closed: true[] = [];
  const i18n = setupI18n({ locale, messages: { [locale]: loadCatalogue(locale) } });
  const view = render(
    <I18nProvider i18n={i18n}>
      <SimulatorPanel
        client={client}
        appId="app1"
        environments={[{ value: "env-dev", label: "Development" }]}
        profiles={[{ value: "ethio-telecom-smpp", label: "Ethio Telecom" }]}
        locales={[{ value: "am", label: "አማርኛ" }]}
        nodeAction={(id) => (id === "qr" ? () => selected.push(id) : undefined)}
        onClose={() => closed.push(true)}
      />
    </I18nProvider>,
  );
  return { selected, closed, view };
}

const phone = () => within(screen.getByRole("region", { name: "Phone screen" })).getByRole("status");
const button = (name: string) => screen.getByRole("button", { name });
/** A disabled button stays focusable, so it says so by `aria-disabled`. */
const isOff = (b: HTMLElement) => b.getAttribute("aria-disabled") === "true" || b.matches(":disabled");
const off = (name: string) => isOff(button(name));
const reply = (text: string) => {
  const field = screen.getByRole("textbox", { name: "Reply" });
  fireEvent.change(field, { target: { value: text } });
  fireEvent.submit(field);
};

describe("the USSD simulator", () => {
  // Verifies: STU-135, USSD-039.
  test("plays from the dial to the end, by keyboard [STU-135]", async () => {
    const { client, sent } = server([menu, page, pin, last]);
    open(client);
    expect(phone().textContent).toBe("Dial a code to start.");
    expect(off("Send") && off("Back")).toBe(true);
    const code = screen.getByRole("textbox", { name: "Number to dial" });
    fireEvent.change(code, { target: { value: "*804#" } });
    fireEvent.submit(code);

    await waitFor(() => expect(phone().textContent).toContain("1. My money"));
    const field = screen.getByRole("textbox", { name: "Reply" }) as HTMLInputElement;
    expect(document.activeElement === field).toBe(true);
    expect(screen.getByText("22 of 182 characters, GSM 7-bit")).toBeTruthy();
    expect(off("Back")).toBe(true);

    reply("1");
    await waitFor(() => expect(phone().textContent).toContain("Birr 100"));
    expect(screen.getByText("Page: wallet/balance")).toBeTruthy();
    expect(screen.queryByRole("note") === null).toBe(true);

    reply("1");
    // The PIN step says that the PIN can be read, and the field forgets what was typed.
    expect((await screen.findByRole("note")).textContent).toContain("USSD cannot hide what is typed");
    reply("4711");
    await waitFor(() => expect(phone().textContent).toContain("The session ended."));
    expect(field.value).toBe("");
    expect(document.body.textContent).not.toContain("4711");
    expect(off("Send")).toBe(true);
    expect(document.activeElement === button("Restart")).toBe(true);
    expect(sent).toEqual([
      { dial: "*804#", profile: "", locale: "", environment: "env-dev" },
      { reply: "1", session: "s1" },
      { reply: "1", session: "s1" },
      { reply: "4711", session: "s1" },
    ]);
  });

  // Verifies: STU-135.
  test("goes back, restarts and hangs up [STU-135]", async () => {
    const { client, sent } = server([page, menu]);
    const { closed, view } = open(client);
    fireEvent.click(button("Dial"));
    await waitFor(() => expect(off("Main menu")).toBe(false));
    fireEvent.click(button("Back"));
    await waitFor(() => expect(phone().textContent).toContain("My money"));
    fireEvent.click(button("Restart"));
    await waitFor(() => expect(phone().textContent).toContain("Birr 100"));
    fireEvent.click(button("Hang up"));
    await waitFor(() => expect(phone().textContent).toBe("Dial a code to start."));
    expect(sent.slice(1)).toEqual([
      { reply: "0", session: "s1" },
      { dial: "*847#", profile: "", locale: "", environment: "env-dev" },
      { end: "s1" },
    ]);
    // Closing the panel hangs up as well.
    fireEvent.click(button("Dial"));
    await waitFor(() => expect(phone().textContent).toContain("Birr 100"));
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Reply" }), { key: "Escape" });
    expect(closed).toEqual([true]);
    view.unmount();
    expect(sent.at(-1)).toEqual({ end: "s1" });
  });

  // Verifies: STU-135, CHN-004.
  test("links what was left out to the canvas [STU-135]", async () => {
    const { selected } = open(server([page]).client);
    fireEvent.click(button("Dial"));
    const list = within(await screen.findByRole("region", { name: "Not shown on USSD" }));
    expect(list.getByText("USSD cannot show an image.")).toBeTruthy();
    fireEvent.click(list.getByRole("button", { name: "Show QrCodeView on the canvas" }));
    expect(selected).toEqual(["qr"]);
    // An element of a page that is not on this canvas is named without a link.
    expect(list.getAllByRole("button")).toHaveLength(1);
    expect(list.getByText("Icon")).toBeTruthy();
  });

  // Verifies: STU-135, USSD-016.
  test("marks a screen that is over the budget [STU-135]", () => {
    const i18n = setupI18n({ locale: "en", messages: { en: loadCatalogue("en") } });
    const { container } = render(
      <I18nProvider i18n={i18n}>
        <BudgetMeter screen={show({ encoding: "ucs2", characters: 83, charactersAllowed: 80 })} />
      </I18nProvider>,
    );
    expect(container.textContent).toContain("83 of 80 characters, Unicode");
    expect(container.textContent).toContain("3 characters too many");
    expect(container.querySelector("[data-over=true]") !== null).toBe(true);
  });

  // Verifies: STU-135.
  test("says when the session is over and why a call was refused [STU-135]", async () => {
    const answers = [
      new ConnectError("PLX-1301: a reply of 70 characters is longer than allowed", Code.InvalidArgument),
      new ConnectError("PLX-4500: the simulated session is over", Code.NotFound),
    ];
    open(server([menu], () => answers.shift()).client);
    fireEvent.click(button("Dial"));
    await waitFor(() => expect(off("Send")).toBe(false));
    reply("7");
    expect((await screen.findByRole("alert")).textContent).toContain("PLX-1301");
    expect(phone().textContent).toContain("My money");
    reply("1");
    await waitFor(() => expect(screen.getByRole("alert").textContent).toBe("The session is over. Dial again."));
    expect(off("Send")).toBe(true);
  });

  // Verifies: STU-135.
  test("lists the errors of a draft that does not compile [STU-135]", async () => {
    const { client } = server([]);
    open({
      ...client,
      simulateStart: async () =>
        create(SimulateStartResponseSchema, { diagnostics: [{ code: "PLX-1106", message: "expected an object" }] }),
    });
    fireEvent.click(button("Dial"));
    expect((await screen.findByRole("alert")).textContent).toContain("PLX-1106 expected an object");
  });

  // Verifies: STU-135, STU-012.
  test("speaks the languages of Studio [STU-135]", () => {
    for (const locale of ["de", "ar"] as const) {
      open(server([]).client, locale);
      const names = screen.getAllByRole("button").map((b) => b.textContent);
      expect(names.some((n) => n === "Send" || n === "Back" || n === "Dial")).toBe(false);
      cleanup();
    }
  });
});

describe("the simulator beside the canvas", () => {
  const documents = [
    {
      kind: "app",
      path: "plux.app.json",
      json: { kind: "app", id: "a", locales: { default: "am", supported: ["am", "en"] } },
    },
    { kind: "plugin", path: "plux.plugin.json", json: { kind: "plugin", id: "p", name: "Wallet" } },
    {
      kind: "page",
      path: "pages/home.json",
      json: {
        kind: "page",
        id: "home",
        key: "home",
        name: "Home",
        root: {
          id: "root",
          type: "Column",
          slots: { children: [{ id: "logo", type: "Text", props: { data: "Hi" } }] },
        },
      },
    },
  ];
  const openCanvas = async (permissions: string[], sent: unknown[] = []) => {
    renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
      permissions,
      documents,
      ussd: { sent, screens: [{ text: "Welcome", leftOut: [{ nodeId: "logo", element: "Text", reason: "hidden" }] }] },
    });
    // The first render of the app in a file loads its routes: it takes longer than the default second.
    const bar = await screen.findByRole("toolbar", { name: "Canvas actions" }, { timeout: 10_000 });
    return within(bar).findByRole("button", { name: "USSD simulator" });
  };

  // Verifies: STU-135.
  test("opens from the action bar, plays the app in development and selects what it left out [STU-135]", async () => {
    const sent: unknown[] = [];
    const opener = await openCanvas(["plugin.edit", "ussd.view", "ussd.simulate"], sent);
    await waitFor(() => expect(isOff(opener)).toBe(false), { timeout: 5000 });
    fireEvent.click(opener);
    const panel = within(await screen.findByRole("region", { name: "USSD simulator" }, { timeout: 5000 }));
    const dial = panel.getByRole("button", { name: "Dial" });
    await waitFor(() => expect(isOff(dial)).toBe(false));
    fireEvent.click(dial);
    await panel.findByText("Welcome");
    expect(sent).toEqual([{ simulate: "*847#", app: "app1", environment: "env-dev", profile: "" }]);
    fireEvent.click(panel.getByRole("button", { name: "Show Text on the canvas" }));
    // The inspector shows the selected element.
    await screen.findByRole("textbox", { name: "data" }, { timeout: 5000 });
    fireEvent.click(panel.getByRole("button", { name: "Close the simulator" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "USSD simulator" }) === null).toBe(true));
  }, 30_000);

  // Verifies: STU-135, SEC-080.
  test("is off without the permission [STU-135]", async () => {
    const opener = await openCanvas(["plugin.edit"]);
    expect(isOff(opener)).toBe(true);
  }, 30_000);
});
