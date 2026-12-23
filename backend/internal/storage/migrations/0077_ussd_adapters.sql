-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The connections to operators and providers as configuration, their sealed
-- secrets, the standby of a short code and the state each instance reports
-- (USSD-002, USSD-010, USSD-011, USSD-037, ADR-0129). Expand-only: a short
-- code had no connection before this migration, so the foreign key holds.

-- A connection made from a profile. The plain fields are here; a secret one
-- appears in ussd_adapter_secrets and nowhere else.
CREATE TABLE ussd_adapters (
    id               uuid        PRIMARY KEY,
    organization_id  uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    name             text        NOT NULL,
    profile          text        NOT NULL,
    kind             text        NOT NULL,
    values           jsonb       NOT NULL DEFAULT '{}',
    -- The ranges the gateway calls from. The ussd role refuses every caller
    -- outside them (USSD-011).
    allowed_networks cidr[]      NOT NULL DEFAULT '{}',
    -- The country the endpoint is declared to stand in; empty when nobody
    -- has said (USSD-037).
    region           text        NOT NULL DEFAULT '',
    enabled          boolean     NOT NULL DEFAULT true,
    -- SHA-256 of the last part of the address an operator calls; NULL for a
    -- connection nobody calls. The part itself is shown once, at creation.
    path_secret_hash bytea,
    version          bigint      NOT NULL DEFAULT 1,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    created_by       text        NOT NULL,
    updated_by       text        NOT NULL,
    CONSTRAINT ussd_adapters_region_form CHECK (region ~ '^([A-Z]{2})?$'),
    CONSTRAINT ussd_adapters_path_secret CHECK (octet_length(path_secret_hash) = 32),
    -- What the tables below refer to, so that none of their rows can join a
    -- connection to another organisation.
    CONSTRAINT ussd_adapters_owner UNIQUE (organization_id, id)
);
CREATE UNIQUE INDEX ussd_adapters_name ON ussd_adapters (organization_id, lower(name));
SELECT plux_tenant_policy('ussd_adapters');
CREATE POLICY plux_ussd_read ON ussd_adapters FOR SELECT USING (plux_in_scope('ussd'));

-- The secret fields of a connection, each sealed on its own (SEC-106). Only
-- the organisation's own transactions read them: the 'ussd' scope has no
-- policy here on purpose, because an instance gets opened secrets from the
-- api role and never the sealed ones from the database.
CREATE TABLE ussd_adapter_secrets (
    adapter_id      uuid  NOT NULL,
    organization_id uuid  NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    name            text  NOT NULL,
    ciphertext      bytea NOT NULL,
    wrapped_key     bytea NOT NULL,
    key_id          text  NOT NULL,
    PRIMARY KEY (adapter_id, name),
    FOREIGN KEY (organization_id, adapter_id) REFERENCES ussd_adapters (organization_id, id) ON DELETE CASCADE
);
CREATE INDEX ussd_adapter_secrets_owner ON ussd_adapter_secrets (organization_id, adapter_id);
SELECT plux_tenant_policy('ussd_adapter_secrets');

-- A connection that serves a code cannot be removed. The check waits for the
-- end of the statement, so that deleting an organisation still removes both.
ALTER TABLE short_codes
    ADD CONSTRAINT short_codes_adapter FOREIGN KEY (organization_id, adapter_id) REFERENCES ussd_adapters (organization_id, id),
    ADD CONSTRAINT short_codes_owner UNIQUE (organization_id, id);

-- The connection that stands by for a code. Nothing switches to it by
-- itself (USSD-010), so it does not keep its connection from being removed.
CREATE TABLE short_code_standby (
    short_code_id   uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    adapter_id      uuid NOT NULL,
    FOREIGN KEY (organization_id, short_code_id) REFERENCES short_codes (organization_id, id) ON DELETE CASCADE,
    FOREIGN KEY (organization_id, adapter_id) REFERENCES ussd_adapters (organization_id, id) ON DELETE CASCADE
);
CREATE INDEX short_code_standby_adapter ON short_code_standby (organization_id, adapter_id);
SELECT plux_tenant_policy('short_code_standby');
CREATE POLICY plux_ussd_read ON short_code_standby FOR SELECT USING (plux_in_scope('ussd'));

-- What each instance of the ussd role says about a connection it runs. The
-- problem is a code and never a message, which could hold an address or a
-- credential of the operator.
CREATE TABLE ussd_adapter_status (
    adapter_id      uuid        NOT NULL,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    instance        text        NOT NULL,
    ready           boolean     NOT NULL,
    problem         text        NOT NULL DEFAULT '',
    at              timestamptz NOT NULL,
    PRIMARY KEY (adapter_id, instance),
    FOREIGN KEY (organization_id, adapter_id) REFERENCES ussd_adapters (organization_id, id) ON DELETE CASCADE,
    CONSTRAINT ussd_adapter_status_problem CHECK (problem ~ '^[A-Za-z0-9_-]{0,64}$')
);
CREATE INDEX ussd_adapter_status_owner ON ussd_adapter_status (organization_id, adapter_id);
SELECT plux_tenant_policy('ussd_adapter_status');
CREATE POLICY plux_ussd_report ON ussd_adapter_status USING (plux_in_scope('ussd')) WITH CHECK (plux_in_scope('ussd'));

-- This migration's part of the rights of the database role plux_ussd
-- (DEP-063). ussd_adapter_secrets is left out, see above.
CREATE FUNCTION plux_ussd_grants_adapters() RETURNS void
    LANGUAGE plpgsql
    AS $$
    BEGIN
        GRANT SELECT ON ussd_adapters, short_code_standby TO plux_ussd;
        GRANT SELECT, INSERT, UPDATE, DELETE ON ussd_adapter_status TO plux_ussd;
    END;
    $$;

SELECT plux_ussd_grants();
