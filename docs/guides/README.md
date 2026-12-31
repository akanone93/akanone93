# Guides

How-to guides for building with Plux. Start with the quick start; the concepts guide explains
the vocabulary the others use.

| Guide | For |
|---|---|
| [Quick start](quick-start.md) | From `flutter create` to a Plux page on a device in ten minutes, then the `plux dev` loop |
| [Concepts](concepts.md) | Apps, plugins, pages, actions, releases and channels |
| [Publish a page and see it on a device](first-release.md) | The release loop on your machine: publish, promote, sync |
| [Host app](host-app.md) | Adding the runtime to your Flutter app |
| [Mini apps](mini-apps.md) | Running apps of partners inside your own |
| [Calls that only your application can read](application-security.md) | Sealed calls, your own session and request key, hints about the phone |
| [Run it locally](run-locally.md) | The stack, the CLI, tests, end-to-end runs and benchmarks |
| [Routing](routing.md) | Pages, navigation and the router adapters |
| [Testing](testing.md) | Testing pages and actions |
| [The institution's own USSD gateway](ussd-gateway.md) | Running `plux-ussd-gateway`, so that no program of the platform sees a typed PIN |
| [Watching the platform from outside](watch.md) | An independent watch of releases, the audit log and signing keys, and a stop key of the owner |
| [USSD operator onboarding](ussd-operators.md) | Getting a mobile operator to production; running the role is in [Running USSD](../operations/ussd.md) |
| [Studio guides](studio/README.md) | Using Plux Studio: canvas and editing, publishing and releases, functions, data, localisation, design system, analytics and replay, experiments and flags, Plux Test, administration and security |

The remaining guides in this directory cover single topics, such as [state](state.md),
[actions](actions.md), [forms](forms.md), [functions](functions.md), [security](security.md) and
[working with AI](ai.md) and the [setup of AI generation](ai-setup.md);
the [CLI reference](../reference/cli.md) lists every command. Operating Studio's backend for
frontend: the [BFF runbook](../operations/studio-bff.md).
