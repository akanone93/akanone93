// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the App navigation form (NAV-005, NAV-006, NAV-008, NAV-011). */
export function appNavigationMessages(i18n: I18n) {
  return {
    title: i18n._({
      id: "appNavigation.title",
      message: "App navigation",
      comment: "Title of the form with the app's not-found page, deep links and tabbed shells.",
    }),
    close: i18n._({
      id: "appNavigation.close",
      message: "Close app navigation",
      comment: "Accessible name of the form's close button.",
    }),
    intro: i18n._({
      id: "appNavigation.intro",
      message: "What an unknown route shows, which links open the app, and its tabs. Every change is saved at once.",
      comment: "First line of the App navigation form.",
    }),
    page: i18n._({ id: "appNavigation.page", message: "Page", comment: "Label of the list of the app's pages." }),
    choosePage: i18n._({
      id: "appNavigation.choosePage",
      message: "Choose a page",
      comment: "Placeholder of a list of the app's pages.",
    }),
    pageOption: (plugin: string, title: string, route: string) =>
      i18n._({
        id: "appNavigation.pageOption",
        message: "{plugin} › {title} ({route})",
        values: { plugin, title, route },
        comment: "A page in a list: its plugin, its title and its route name.",
      }),
    nativeOption: (route: string) =>
      i18n._({
        id: "appNavigation.nativeOption",
        message: "{route} (native screen)",
        values: { route },
        comment: "A native screen of the host app in a list of pages, by its route name.",
      }),
    missingOption: (route: string) =>
      i18n._({
        id: "appNavigation.missingOption",
        message: "{route} (not found)",
        values: { route },
        comment: "A route name in a list of pages that no page has any more.",
      }),
    notFound: i18n._({
      id: "appNavigation.notFound",
      message: "Not-found page",
      comment: "Heading and field: the page an unknown route opens.",
    }),
    notFoundHelp: i18n._({
      id: "appNavigation.notFoundHelp",
      message: "Shown when a link, a notification or an action names a route the app does not have.",
      comment: "Under the Not-found page heading.",
    }),
    notFoundNone: i18n._({
      id: "appNavigation.notFoundNone",
      message: "Plux's own, or the host app's",
      comment: "Choice of the not-found page: no page of the app; the host app's page or Plux's is shown.",
    }),
    links: i18n._({
      id: "appNavigation.links",
      message: "Deep links",
      comment: "Heading: the links from outside that open pages of the app.",
    }),
    linksHelp: (example: string) =>
      i18n._({
        id: "appNavigation.linksHelp",
        message:
          "Every page already answers {example} on the hosts below. A path gives a page an address of its own; its other parameters come from the query.",
        values: { example },
        comment: "Under the Deep links heading. {example} is an address pattern such as https://…/p/route-name.",
      }),
    path: i18n._({ id: "appNavigation.path", message: "Path", comment: "Label of a deep link's path pattern." }),
    pathNamed: (path: string) =>
      i18n._({
        id: "appNavigation.pathNamed",
        message: "Path {path}",
        values: { path },
        comment: "Accessible name of a deep link's row in the list.",
      }),
    pathParams: (names: string) =>
      i18n._({
        id: "appNavigation.pathParams",
        message: "Parameters: {names}",
        values: { names },
        comment: "Under a deep link's page: the page's parameters, which the path can name in braces.",
      }),
    newPath: i18n._({
      id: "appNavigation.newPath",
      message: "New path",
      comment: "Label of the field for a new path.",
    }),
    newPathPage: i18n._({
      id: "appNavigation.newPathPage",
      message: "Page of the new path",
      comment: "Label of the list of pages for a new path.",
    }),
    addPath: i18n._({ id: "appNavigation.addPath", message: "Add path", comment: "Button that adds the new path." }),
    removePath: (path: string) =>
      i18n._({
        id: "appNavigation.removePath",
        message: "Remove path {path}",
        values: { path },
        comment: "Accessible name of the button that removes a deep link's path.",
      }),
    pathForm: (example: string) =>
      i18n._({
        id: "appNavigation.pathForm",
        message:
          "A path starts with a slash and has parts of letters, digits, dots, underscores, tildes and hyphens, or a parameter in braces, such as {example}.",
        values: { example },
        comment: "Shown when a path has a form that is not allowed.",
      }),
    pathReserved: i18n._({
      id: "appNavigation.pathReserved",
      message: "Paths under /p/ are reserved: every page answers there by its route name.",
      comment: "Shown when a path starts with /p/.",
    }),
    hosts: i18n._({
      id: "appNavigation.hosts",
      message: "Hosts",
      comment: "Heading of the list of web hosts whose https links open the app.",
    }),
    newHost: i18n._({
      id: "appNavigation.newHost",
      message: "New host",
      comment: "Label of the field for a new host.",
    }),
    addHost: i18n._({ id: "appNavigation.addHost", message: "Add host", comment: "Button that adds the new host." }),
    removeHost: (host: string) =>
      i18n._({
        id: "appNavigation.removeHost",
        message: "Remove host {host}",
        values: { host },
        comment: "Accessible name of the button that removes a host.",
      }),
    hostForm: i18n._({
      id: "appNavigation.hostForm",
      message: "A host is a domain in lower case without https://, such as app.example.com.",
      comment: "Shown when a host has a form that is not allowed.",
    }),
    noHosts: i18n._({ id: "appNavigation.noHosts", message: "No hosts", comment: "The app has no web hosts." }),
    schemes: i18n._({
      id: "appNavigation.schemes",
      message: "Custom schemes",
      comment: "Heading of the list of the app's own link schemes, as in my-app://.",
    }),
    newScheme: i18n._({
      id: "appNavigation.newScheme",
      message: "New scheme",
      comment: "Label of the field for a new link scheme.",
    }),
    addScheme: i18n._({
      id: "appNavigation.addScheme",
      message: "Add scheme",
      comment: "Button that adds the new link scheme.",
    }),
    removeScheme: (scheme: string) =>
      i18n._({
        id: "appNavigation.removeScheme",
        message: "Remove scheme {scheme}",
        values: { scheme },
        comment: "Accessible name of the button that removes a link scheme.",
      }),
    schemeForm: i18n._({
      id: "appNavigation.schemeForm",
      message:
        "A scheme starts with a lower-case letter and has lower-case letters, digits, +, . and -, such as my-app.",
      comment: "Shown when a link scheme has a form that is not allowed.",
    }),
    schemeReserved: i18n._({
      id: "appNavigation.schemeReserved",
      message: "http and https links are for the hosts.",
      comment: "Shown when a person adds http or https as a custom link scheme.",
    }),
    noSchemes: i18n._({
      id: "appNavigation.noSchemes",
      message: "No custom schemes",
      comment: "The app has no link schemes of its own.",
    }),
    taken: i18n._({
      id: "appNavigation.taken",
      message: "It is in the list already.",
      comment: "Shown when a path, host or scheme is there already.",
    }),
    shells: i18n._({
      id: "appNavigation.shells",
      message: "Tabbed shells",
      comment: "Heading: groups of pages under a tab bar.",
    }),
    shellsHelp: i18n._({
      id: "appNavigation.shellsHelp",
      message: "A shell shows pages as tabs, each with its own way back. The action switchTab selects one by its key.",
      comment: "Under the Tabbed shells heading. switchTab is the name of an action; do not translate it.",
    }),
    noShells: i18n._({
      id: "appNavigation.noShells",
      message: "No tabbed shells",
      comment: "The app has no tabbed shells.",
    }),
    addShell: i18n._({
      id: "appNavigation.addShell",
      message: "Add shell",
      comment: "Button that adds a tabbed shell with the app's first two pages as tabs.",
    }),
    shellNeeds: i18n._({
      id: "appNavigation.shellNeeds",
      message: "A shell has at least two tabs: make a second page first.",
      comment: "Shown when the app has fewer than two pages.",
    }),
    shellNamed: (key: string) =>
      i18n._({
        id: "appNavigation.shellNamed",
        message: "Shell {key}",
        values: { key },
        comment: "Accessible name of a shell's part of the form, by its key.",
      }),
    shellKey: i18n._({
      id: "appNavigation.shellKey",
      message: "Shell key",
      comment: "Label of a shell's key, by which the host app names it.",
    }),
    removeShell: (key: string) =>
      i18n._({
        id: "appNavigation.removeShell",
        message: "Remove shell {key}",
        values: { key },
        comment: "Accessible name of the button that removes a shell.",
      }),
    addTab: (shell: string) =>
      i18n._({
        id: "appNavigation.addTab",
        message: "Add tab to {shell}",
        values: { shell },
        comment: "Button that adds a tab to the shell with that key.",
      }),
    tabNamed: (key: string) =>
      i18n._({
        id: "appNavigation.tabNamed",
        message: "Tab {key}",
        values: { key },
        comment: "Accessible name of a tab's row, by its key.",
      }),
    tabKey: i18n._({
      id: "appNavigation.tabKey",
      message: "Key",
      comment: "Label of a tab's key, by which the action switchTab names it.",
    }),
    keyForm: i18n._({
      id: "appNavigation.keyForm",
      message: "Use lower-case letters, digits and single hyphens, starting with a letter, 64 characters at most.",
      comment: "Shown when a shell's or a tab's key has a form that is not allowed.",
    }),
    tabTaken: i18n._({
      id: "appNavigation.tabTaken",
      message: "Another tab of this shell has this key.",
      comment: "Shown when two tabs of one shell would have the same key.",
    }),
    shellTaken: i18n._({
      id: "appNavigation.shellTaken",
      message: "Another shell has this key.",
      comment: "Shown when two shells would have the same key.",
    }),
    labelKind: i18n._({
      id: "appNavigation.labelKind",
      message: "Label is",
      comment: "Label of the choice of what a tab's label is: text, a translated text, or a PXL expression.",
    }),
    kindText: i18n._({ id: "appNavigation.kindText", message: "Text", comment: "A tab's label is this text." }),
    kindTranslation: i18n._({
      id: "appNavigation.kindTranslation",
      message: "Translated text",
      comment: "A tab's label is the text of a translation key, in the user's language.",
    }),
    kindExpression: i18n._({
      id: "appNavigation.kindExpression",
      message: "PXL expression",
      comment: "A tab's label is the value of an expression in PXL, Plux's expression language.",
    }),
    label: i18n._({ id: "appNavigation.label", message: "Label", comment: "Label of the field with a tab's label." }),
    labelNeeded: i18n._({
      id: "appNavigation.labelNeeded",
      message: "Enter an expression.",
      comment: "Shown when the expression of a tab's label is empty.",
    }),
    translationOption: (key: string, text: string) =>
      i18n._({
        id: "appNavigation.translationOption",
        message: "{text} ({key})",
        values: { key, text },
        comment: "A translation key in a list: its text in the app's default language, then the key.",
      }),
    icon: i18n._({ id: "appNavigation.icon", message: "Icon", comment: "Label of the field with a tab's icon." }),
    iconExpression: (expression: string) =>
      i18n._({
        id: "appNavigation.iconExpression",
        message: "Chosen by {expression}. Picking an icon replaces it.",
        values: { expression },
        comment: "Under a tab's icon that a PXL expression chooses.",
      }),
    moveUp: (key: string) =>
      i18n._({
        id: "appNavigation.moveUp",
        message: "Move tab {key} up",
        values: { key },
        comment: "Accessible name of the button that moves a tab one place earlier.",
      }),
    moveDown: (key: string) =>
      i18n._({
        id: "appNavigation.moveDown",
        message: "Move tab {key} down",
        values: { key },
        comment: "Accessible name of the button that moves a tab one place later.",
      }),
    removeTab: (key: string) =>
      i18n._({
        id: "appNavigation.removeTab",
        message: "Remove tab {key}",
        values: { key },
        comment: "Accessible name of the button that removes a tab.",
      }),
  };
}

export type AppNavigationMessages = ReturnType<typeof appNavigationMessages>;
