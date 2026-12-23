# W-0003 Two databases per institution: money apart from persons

**Status:** Accepted, 2026-12-22

## Context

A shared installation serves many institutions. A mistake must never show the data of one institution to another. Personal data must be deletable, while financial records must be kept for many years. Backups and moves of one institution must not affect others.

## Decision

1. Each institution has two PostgreSQL databases: `core` for money, movements, products and work, and `vault` for persons, credentials and consents. The installation has one small database `directory`. (Since [W-0015](w-0015-cells-and-parts.md) the guard has a third database of its own, and there is no common `directory` at run time.)
2. `core` refers to a person only by the party ID. Names, phone numbers, identity numbers and images never enter it.
3. Each party has two data keys, one for contact data and one for everything else, wrapped by the institution's key. Destroying them erases the person, also in backups.
4. A connection belongs to one institution for its whole life. The institution is chosen from a verified source before a connection is taken.

## Consequences

- Isolation is given by the database server, not by a condition in each query.
- One institution can be backed up, restored, moved or deleted alone.
- A payment that needs a name (for example a message or an outside transfer) reads it through the parties interface at the moment of use.
- Hundreds of institutions mean hundreds of databases. Migrations run per institution, connections are pooled per institution, and `QLT-017` is tested with 200 institutions.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| One database with a tenant column and row-level rules | One wrong query or role exposes everyone; no separate restore |
| One database per institution without the split | Erasing a person would touch financial history; every person with access to money data would also see names |
| One schema per institution | Weak limits on resources, no separate restore to a point in time |
