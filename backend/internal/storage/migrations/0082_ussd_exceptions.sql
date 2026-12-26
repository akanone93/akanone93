-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- The exceptions that let a text channel into what its level of assurance
-- would refuse (USSD-026, ADR-0127). Expand-only: rows and code of the
-- previous version stay valid.

CREATE TABLE ussd_exceptions (
    id                      uuid        PRIMARY KEY,
    organization_id         uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id                  uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    environment_id          uuid        NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
    channel                 text        NOT NULL,
    -- The identifiers of what it opens; empty for the whole app.
    guards                  text[]      NOT NULL DEFAULT '{}',
    -- What a session must have verified, all of them.
    factors                 text[]      NOT NULL,
    accept_unknown_sim_swap boolean     NOT NULL DEFAULT false,
    reason                  text        NOT NULL,
    expires_at              timestamptz NOT NULL,
    state                   text        NOT NULL DEFAULT 'requested',
    -- The approval engine's request; no reference, because the engine keeps
    -- its requests on its own terms.
    approval_request_id     uuid        NOT NULL,
    requested_by            text        NOT NULL,
    requested_at            timestamptz NOT NULL,
    approved_by             text        NOT NULL DEFAULT '',
    approved_at             timestamptz,
    -- Who ended it and why, for one that was revoked, refused or expired.
    ended_by                text        NOT NULL DEFAULT '',
    ended_reason            text        NOT NULL DEFAULT '',
    ended_at                timestamptz,
    version                 bigint      NOT NULL DEFAULT 1,
    CONSTRAINT ussd_exceptions_channel CHECK (channel IN ('ussd')),
    CONSTRAINT ussd_exceptions_factors CHECK (cardinality(factors) > 0 AND factors <@ ARRAY['sim', 'pin', 'inapp']),
    CONSTRAINT ussd_exceptions_sim CHECK (NOT accept_unknown_sim_swap OR 'sim' = ANY (factors)),
    CONSTRAINT ussd_exceptions_state CHECK (state IN ('requested', 'active', 'revoked', 'expired')),
    CONSTRAINT ussd_exceptions_approved CHECK (state <> 'active' OR (approved_at IS NOT NULL AND approved_by <> '')),
    CONSTRAINT ussd_exceptions_ended CHECK ((state IN ('revoked', 'expired')) = (ended_at IS NOT NULL))
);
CREATE INDEX ussd_exceptions_app ON ussd_exceptions (app_id, environment_id, id);
CREATE INDEX ussd_exceptions_environment ON ussd_exceptions (environment_id);
-- What the job that activates and ends them looks for.
CREATE INDEX ussd_exceptions_open ON ussd_exceptions (organization_id) WHERE state IN ('requested', 'active');
SELECT plux_tenant_policy('ussd_exceptions');
SELECT plux_app_policy('ussd_exceptions');
CREATE POLICY plux_ussd_read ON ussd_exceptions FOR SELECT USING (plux_in_scope('ussd') AND state = 'active');

-- This migration's part of the rights of the database role plux_ussd
-- (DEP-063): what an exception opens, not who asked for it or why.
CREATE FUNCTION plux_ussd_grants_exceptions() RETURNS void
    LANGUAGE sql
    AS $$
        GRANT SELECT (id, organization_id, app_id, environment_id, channel, guards, factors, accept_unknown_sim_swap, expires_at, state)
            ON ussd_exceptions TO plux_ussd;
    $$;
SELECT plux_ussd_grants();
