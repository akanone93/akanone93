# Portal Design

| File | Content |
|---|---|
| [portal-ui-standard.md](portal-ui-standard.md) | The supplied standard: principles, tokens, typography, layout, motion, components, page types, source code of the shared parts. Unchanged copy; it is the base |
| [portal-ui-extensions.md](portal-ui-extensions.md) | Additions for money and operations: signs, frames, layouts, components, signing, words, checks (`UIX`) |
| [operations-portal.md](operations-portal.md) | Staff workspace and safety console: common behaviour, navigation, index of pages (`PRT-001` onwards) |
| [business-portal.md](business-portal.md) | Workspace of companies, shops and partners, and the pages without a sign-in: common behaviour, asking the phone, navigation, index of pages (`PRT-500` onwards) |
| [pages/](pages/) | The pages themselves, one file for each area; the files of the business portal begin with `biz-` |
| [reference/](reference/README.md) | Working source of every added part, sample pages, checks and pictures |

A session that builds a page reads the extensions, the common part of its portal and the one file of its area.

Order when they disagree: the standard, then the extensions, then the common part of a portal, then a page. A page never introduces a style of its own.

The look of the **app** follows the platform's theme, coloured by the brand document of the institution ([configuration](../modules/configuration.md)). It is not part of this folder.
