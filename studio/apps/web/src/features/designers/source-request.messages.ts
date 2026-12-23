// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";

/** Messages of the fields that ask an API for data (DAT-001, DAT-003, DAT-004). */
export function requestMessages(i18n: I18n) {
  return {
    baseUrl: i18n._({
      id: "designers.source.baseUrl",
      message: "Base URL",
      comment: "Label of the list that chooses the app variable holding the address of an API.",
    }),
    baseUrlHelp: i18n._({
      id: "designers.source.baseUrlHelp",
      message: "The address of the API, kept as an app variable so each environment can have its own.",
      comment: "Help under the base URL of a data source.",
    }),
    baseUrlChoose: i18n._({
      id: "designers.source.baseUrlChoose",
      message: "Choose a variable",
      comment: "Placeholder of the list of app variables for the base URL.",
    }),
    baseUrlNone: i18n._({
      id: "designers.source.baseUrlNone",
      message: "The app has no address yet. Add one below.",
      comment: "Help under the base URL when the app declares no variable that can hold one.",
    }),
    baseUrlIn: (environment: string, url: string) =>
      i18n._({
        id: "designers.source.baseUrlIn",
        message: "{environment}: {url}",
        values: { environment, url },
        comment: "One environment and the address it uses, e.g. Production: https://api.example.com.",
      }),
    baseUrlMissing: i18n._({
      id: "designers.source.baseUrlMissing",
      message: "no address yet",
      comment: "Shown in place of the address when an environment gives the variable no value.",
    }),
    baseUrlNew: i18n._({
      id: "designers.source.baseUrlNew",
      message: "New base URL",
      comment: "Button that opens the fields for a new API address.",
    }),
    baseUrlName: i18n._({
      id: "designers.source.baseUrlName",
      message: "Variable name",
      comment: "Label of the name of the new app variable that holds an API address.",
    }),
    baseUrlNameTaken: i18n._({
      id: "designers.source.baseUrlNameTaken",
      message: "The app already has a variable with this name.",
      comment: "Error under the name of a new variable.",
    }),
    baseUrlNameBad: i18n._({
      id: "designers.source.baseUrlNameBad",
      message: "Start with a small letter and use only letters and digits.",
      comment: "Error under a name that is not lowerCamelCase.",
    }),
    baseUrlFor: (environment: string) =>
      i18n._({
        id: "designers.source.baseUrlFor",
        message: "Address in {environment}",
        values: { environment },
        comment: "Label of the API address used in one environment; {environment} is its name.",
      }),
    baseUrlAdd: i18n._({
      id: "designers.source.baseUrlAdd",
      message: "Add base URL",
      comment: "Button that adds the new API address to the app.",
    }),
    baseUrlFill: i18n._({
      id: "designers.source.baseUrlFill",
      message: "Add the missing addresses",
      comment: "Button that opens fields for the environments in which an API has no address yet.",
    }),
    baseUrlChange: i18n._({
      id: "designers.source.baseUrlChange",
      message: "Change the addresses",
      comment: "Button that opens the addresses an API has in each environment, to change or remove them.",
    }),
    baseUrlSet: i18n._({
      id: "designers.source.baseUrlSet",
      message: "Set the addresses",
      comment: "Button that gives an API its address in more environments.",
    }),
    baseUrlNoApp: i18n._({
      id: "designers.source.baseUrlNoApp",
      message: "The app cannot be edited now, so no address can be added.",
      comment: "Shown when the app's document is read-only or not loaded.",
    }),
    hostRefused: (host: string) =>
      i18n._({
        id: "designers.source.hostRefused",
        message:
          "The plugin cannot reach {host}: a domain has at least two parts of letters, digits and hyphens, such as api.example.com.",
        values: { host },
        comment:
          "Shown instead of the button that lets a plugin reach a host, when the host cannot be one of its domains.",
      }),
    allowHost: (host: string) =>
      i18n._({
        id: "designers.source.allowHost",
        message: "Let this plugin reach {host}",
        values: { host },
        comment: "Button that adds a domain to the ones the plugin may connect to; {host} is the domain.",
      }),
    path: i18n._({
      id: "designers.source.path",
      message: "Path",
      comment: "Label of the path of an API request, e.g. /tasks.",
    }),
    pathHelp: (brace: string) =>
      i18n._({
        id: "designers.source.pathHelp",
        message: "Starts with /. A name in braces, such as {brace}, takes the parameter of that name.",
        values: { brace },
        comment: "Help under the path of an API request; {brace} is an example like /tasks/{id}.",
      }),
    method: i18n._({
      id: "designers.source.method",
      message: "Method",
      comment: "Label of the HTTP method.",
    }),
    params: i18n._({
      id: "designers.source.params",
      message: "Parameters",
      comment: "Heading of the parameters a request sends.",
    }),
    paramsHelpGet: i18n._({
      id: "designers.source.paramsHelpGet",
      message: "Fill the names in the path; the others go into the address as a query.",
      comment: "Help over the parameters of a request that reads with GET.",
    }),
    paramsHelpPost: i18n._({
      id: "designers.source.paramsHelpPost",
      message: "Fill the names in the path; the others are sent as a JSON body.",
      comment: "Help over the parameters of a request that reads with POST.",
    }),
    paramsHelpDb: i18n._({
      id: "designers.source.paramsHelpDb",
      message: "Values the conditions of the filter can compare with.",
      comment: "Help over the parameters of a database source.",
    }),
    paramAdd: i18n._({
      id: "designers.source.paramAdd",
      message: "Add parameter",
      comment: "Button that adds a parameter.",
    }),
    headers: i18n._({
      id: "designers.source.headers",
      message: "Headers and sign-in",
      comment: "Heading of the headers and the sign-in of a request.",
    }),
    headersHelp: i18n._({
      id: "designers.source.headersHelp",
      message: "Never write a key, token or password here: the headers are part of the app and anyone can read them.",
      comment: "Help over the headers of a request.",
    }),
    headerAdd: i18n._({
      id: "designers.source.headerAdd",
      message: "Add header",
      comment: "Button that adds a request header.",
    }),
    headerSecret: i18n._({
      id: "designers.source.headerSecret",
      message:
        "This header carries a credential, and everything in the app can be read by anyone who has it. Turn on “Send the user's sign-in” or call the API through the Plux gateway, which keeps keys on the server.",
      comment: "Error under a header such as Authorization that the compiler refuses.",
    }),
    auth: i18n._({
      id: "designers.source.auth",
      message: "Send the user's sign-in",
      comment: "Label of the switch that sends the signed-in user's token with each request.",
    }),
    authHelp: i18n._({
      id: "designers.source.authHelp",
      message: "The app that hosts Plux supplies the token and renews it.",
      comment: "Help beside the switch that sends the user's token.",
    }),
    response: i18n._({
      id: "designers.source.response",
      message: "Response",
      comment: "Heading of the fields that say how the answer of an API becomes the source's value.",
    }),
    select: i18n._({
      id: "designers.source.select",
      message: "Take the value from",
      comment: "Label of the path to the value inside an API's answer.",
    }),
    selectHelp: i18n._({
      id: "designers.source.selectHelp",
      message: "Names joined by dots, such as items or data.0.name. Empty takes the whole answer.",
      comment: "Help under the path to the value inside an API's answer.",
    }),
    responseType: i18n._({
      id: "designers.source.responseType",
      message: "Read the answer as",
      comment: "Label of the type of an API's answer before it is transformed.",
    }),
    responseTypeHelp: i18n._({
      id: "designers.source.responseTypeHelp",
      message: "Only for a transform: the type of the answer, which the expression reads as response.",
      comment: "Help under the type of an API's answer.",
    }),
    transform: i18n._({
      id: "designers.source.transform",
      message: "Transform",
      comment: "Label of the expression that turns an API's answer into the source's value.",
    }),
    transformHelp: i18n._({
      id: "designers.source.transformHelp",
      message: "An expression over response that gives the source's type, such as response.total.",
      comment: "Help under the transform expression.",
    }),
  };
}
