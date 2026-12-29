<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Data

The **Data** area of an app holds the plugin's **data sources** (REST and GraphQL) and the
**collections** of its on-device database. The concepts are in the [data guide](../data.md) and
the [database guide](../database.md); this guide covers the screens.

## Review and import data sources

1. Open **Data** and choose the plugin and the environment. **API definitions** lists the plugin's
   data sources with their kind and type.
2. **Import an API definition** reads an OpenAPI document or a GraphQL schema (with its operations)
   and shows the sources it can add. **Apply** writes them to the plugin's draft; imported sources
   are not saved until you apply. A construct with no Plux type is reported and left out.
3. Open a source for its **Operations**, **Schemas** and **Base URL**. The base URL is an app
   variable; the page shows the **URL** each environment sets, and tells you when none does. Edit
   the variables in the app document.
4. Choose whether the source goes **Through the Plux gateway** (the default) or **Straight to the
   origin**, as the [gateway guide](../gateway.md) describes.

The command-line equivalents are `plux import openapi` and `plux import graphql`
([CLI reference](../../reference/cli.md)).

## Configure a data source

The **data source designer** configures every setting of a source in a form. Open it on the plugin
canvas: **Editors** › **Data sources**.

1. **Add data source**, then give it a **Name**, a **Kind** and a **Value type**: one value, a list or
   a map, of one of your own types or a built-in one.
2. Fill in where the data comes from:

   | Kind | What it needs |
   |---|---|
   | REST API | **Base URL**, **Path** and **Method** |
   | GraphQL API | **Base URL**, **Path** and the **Query** |
   | WebSocket stream, Server-sent events | **Base URL** and **Path** |
   | On-device database | **Collection**, and optionally conditions, an order and an amount |
   | Fixed data | The **Value**, filled in field by field from its type or as JSON |

3. Open the sections you need. **Parameters** are values or PXL expressions: a name in the path, as in
   `/tasks/{id}`, takes the parameter of that name. **Headers and sign-in** sends the user's sign-in.
   **Response** picks the value inside the answer, or transforms it. The others are:

   | Section | What it does |
   |---|---|
   | **Operations** | Further requests to the same API that the `apiCall` step runs: each has a method and path or a query, an input and output type, and can wait while offline, upload a file or download one |
   | **Live updates** | The subscription of a GraphQL source, which the `subscribe` step opens |
   | **Message after connecting** | What a WebSocket sends each time it connects, such as the channel to listen to |
   | **Cache** | Whether answers are kept on the device, and for how long |
   | **Pages** | How a long list is loaded in parts |
   | **When it loads or changes** | The action graph to run when the source has loaded, fails, receives a message or sends a queued change |
   | **Empty and error states** | What the canvas shows when you preview these states |

4. **Apply** writes the draft to the plugin. Closing the designer, leaving the page or reloading it with a draft that
   is not applied asks first.

The **Base URL** is an app variable with an address in each environment. **New base URL** adds one,
**Change the addresses** corrects those it has, wherever they came from (an emptied field takes the address away),
and **Let this plugin reach …** adds its domain to the ones the plugin may connect to. A host that cannot be a domain,
such as `localhost`, is not offered, and the form says why.

The designer asks the compiler about the draft while you work. A problem appears at its field, and a
closed section counts the ones inside. You can apply a draft with such problems, but a release needs
them solved. A header that carries a credential, such as `Authorization`, cannot be applied: everything
in an app can be read by anyone who has it. Turn on **Send the user's sign-in**, or keep the key on the
server with the [gateway](../gateway.md).

An action graph handles one kind of event: use another for an event that carries other data.

Changing the **Kind** keeps the settings the new kind has too and drops the others. Settings Studio does
not know, which an import can bring, are listed at the end and stay until you remove them.

Two settings are not in the designer. The **route** and the fields a **transaction** signs are on the
source's page in the **Data** area.

A source of the kind **Plux Function** is not loaded by apps yet. Call the function from an action and
keep its result in the state.

## Edit mocks

**Edit the mock** opens the mock of an operation as JSON. The canvas shows the mock while no real
data is available, and the **Data state** switch (*Success*, *Loading*, *Empty*, *Error*) previews
the others. **Use this mock** keeps your edit; invalid JSON is refused.

**Mock data with AI**, under **Data** › **Data sources** of the plugin canvas, fills the mocks from a
description such as "eight products of a tea shop" ([working with AI](../ai.md)).

## Design collections

**Collections** lists the on-device database collections of the plugin. Open one to edit its
**Key**, **Primary key**, **Indexes** (one per line, fields separated by commas) and **Fields**,
and to see which fields are marked **sensitive**. **Migration plans** list the steps
from each earlier version; **Preview the migration** shows what a migration from the last release
does to its data before you publish.

Problems in a draft appear under **Problems**; the validator is the same one the server runs. A
draft that is read-only is held by another editor ([locks](canvas.md#undo-locks-and-conflicts)).
