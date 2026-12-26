-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- AI generation (P12; ADR-0017, ADR-0134, ADR-0135): the providers and
-- models an administrator sets up, what an organisation allows, the requests
-- of people with what the model proposed, and what they consumed.
--
-- Expand-only (DEP-030): new tables, and one column that may be NULL.

-- A provider speaks the OpenAI-compatible chat completions API (AI-001).
-- organization_id is NULL for a provider of the installation, which its
-- administrator offers to every organisation or to those in offered_to; an
-- organisation's own provider is offered to nobody else. secret is the
-- credential, sealed with envelope encryption and bound to the provider's
-- identifier (SEC-106); NULL for a server that takes none.
CREATE TABLE ai_providers (
    id              uuid        PRIMARY KEY,
    organization_id uuid        REFERENCES organizations (id) ON DELETE CASCADE,
    key             text        NOT NULL,
    name            text        NOT NULL,
    base_url        text        NOT NULL,
    secret          bytea,
    secret_hint     text        NOT NULL DEFAULT '',
    enabled         boolean     NOT NULL DEFAULT true,
    offered_to_all  boolean     NOT NULL DEFAULT false,
    offered_to      uuid[]      NOT NULL DEFAULT '{}',
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ai_providers_key_form CHECK (key ~ '^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$'),
    CONSTRAINT ai_providers_offer CHECK (organization_id IS NULL OR (NOT offered_to_all AND offered_to = '{}'))
);
CREATE UNIQUE INDEX ai_providers_key
    ON ai_providers (COALESCE(organization_id, '00000000-0000-0000-0000-000000000000'::uuid), key);

-- An organisation manages its own rows and reads what it is offered; the
-- installation scope is declared only for an installation administrator.
ALTER TABLE ai_providers ENABLE ROW LEVEL SECURITY;
ALTER TABLE ai_providers FORCE ROW LEVEL SECURITY;
CREATE POLICY plux_tenant ON ai_providers
    USING (organization_id = plux_current_organization() OR plux_in_scope('installation'))
    WITH CHECK (organization_id = plux_current_organization() OR plux_in_scope('installation'));
CREATE POLICY plux_offered ON ai_providers FOR SELECT
    USING (organization_id IS NULL AND (offered_to_all OR plux_current_organization() = ANY (offered_to)));

-- A model of a provider. profile is what the server measured the model to do
-- (ADR-0017); nothing is assumed of a model before its test. context_tokens
-- is the size of its context window, 0 while nobody has said it.
CREATE TABLE ai_models (
    id              uuid        PRIMARY KEY,
    provider_id     uuid        NOT NULL REFERENCES ai_providers (id) ON DELETE CASCADE,
    organization_id uuid        REFERENCES organizations (id) ON DELETE CASCADE,
    model           text        NOT NULL,
    name            text        NOT NULL,
    context_tokens  integer     NOT NULL DEFAULT 0,
    profile         jsonb       NOT NULL DEFAULT '{}',
    test_status     text        NOT NULL DEFAULT 'untested',
    test_code       text        NOT NULL DEFAULT '',
    test_message    text        NOT NULL DEFAULT '',
    tested_at       timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider_id, model),
    CONSTRAINT ai_models_context CHECK (context_tokens >= 0),
    CONSTRAINT ai_models_test CHECK (test_status IN ('untested', 'testing', 'passed', 'failed'))
);
ALTER TABLE ai_models ENABLE ROW LEVEL SECURITY;
ALTER TABLE ai_models FORCE ROW LEVEL SECURITY;
CREATE POLICY plux_tenant ON ai_models
    USING (organization_id = plux_current_organization() OR plux_in_scope('installation'))
    WITH CHECK (organization_id = plux_current_organization() OR plux_in_scope('installation'));
-- A model is offered with its provider: the inner query sees only the
-- providers this organisation may see.
CREATE POLICY plux_offered ON ai_models FOR SELECT
    USING (organization_id IS NULL AND EXISTS (SELECT 1 FROM ai_providers p WHERE p.id = provider_id));

-- Which model does a task, and which one takes over when its provider is
-- down. The task 'default' serves every task without a row of its own; an
-- organisation's rows win over the installation's (organization_id NULL).
CREATE TABLE ai_task_models (
    id                uuid        PRIMARY KEY,
    organization_id   uuid        REFERENCES organizations (id) ON DELETE CASCADE,
    task              text        NOT NULL,
    model_id          uuid        NOT NULL REFERENCES ai_models (id) ON DELETE CASCADE,
    fallback_model_id uuid        REFERENCES ai_models (id) ON DELETE SET NULL,
    updated_at        timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ai_task_models_differ CHECK (fallback_model_id IS DISTINCT FROM model_id)
);
CREATE UNIQUE INDEX ai_task_models_task
    ON ai_task_models (COALESCE(organization_id, '00000000-0000-0000-0000-000000000000'::uuid), task);
ALTER TABLE ai_task_models ENABLE ROW LEVEL SECURITY;
ALTER TABLE ai_task_models FORCE ROW LEVEL SECURITY;
CREATE POLICY plux_tenant ON ai_task_models
    USING (organization_id = plux_current_organization() OR plux_in_scope('installation'))
    WITH CHECK (organization_id = plux_current_organization() OR plux_in_scope('installation'));
CREATE POLICY plux_offered ON ai_task_models FOR SELECT USING (organization_id IS NULL);

-- What an organisation allows (AI-040): no AI, only models that run inside
-- the installation, or every provider. Without a row it is off.
CREATE TABLE ai_policies (
    organization_id uuid        PRIMARY KEY REFERENCES organizations (id) ON DELETE CASCADE,
    providers       text        NOT NULL,
    updated_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ai_policies_providers CHECK (providers IN ('off', 'local', 'any'))
);
SELECT plux_tenant_policy('ai_policies');

-- A person's request and what the model proposed (AI-005, D-18). It is
-- deleted, prompt and changes included, when expires_at has passed (AI-043).
-- plugin_id is NULL when the request is about the app's own documents.
CREATE TABLE ai_proposals (
    id              uuid        PRIMARY KEY,
    organization_id uuid        NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    app_id          uuid        NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    plugin_id       uuid        REFERENCES plugins (id) ON DELETE CASCADE,
    user_id         uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    task            text        NOT NULL,
    prompt          text        NOT NULL,
    -- document and nodes are what the person had open and selected.
    document        text        NOT NULL DEFAULT '',
    nodes           text[]      NOT NULL DEFAULT '{}',
    -- follows is the proposal this one refines, which it replaces.
    follows         uuid        REFERENCES ai_proposals (id) ON DELETE SET NULL,
    status          text        NOT NULL DEFAULT 'queued',

    -- The run. A process renews lease_until while it works on the request;
    -- once it has passed, another process takes over. draft is the hash of
    -- the draft the model was shown: stored answers fit only the same one.
    attempts        integer     NOT NULL DEFAULT 0,
    lease_until     timestamptz,
    draft           bytea,

    -- Who answered and what it took. The names are kept because a provider
    -- or model can be deleted while its proposals are still shown.
    provider        text        NOT NULL DEFAULT '',
    model           text        NOT NULL DEFAULT '',
    local           boolean     NOT NULL DEFAULT false,
    prompt_version  text        NOT NULL DEFAULT '',
    calls           integer     NOT NULL DEFAULT 0,
    repairs         integer     NOT NULL DEFAULT 0,
    input_tokens    bigint      NOT NULL DEFAULT 0,
    output_tokens   bigint      NOT NULL DEFAULT 0,
    cached_tokens   bigint      NOT NULL DEFAULT 0,
    estimated       boolean     NOT NULL DEFAULT false,

    -- The result: ops.Change values, diagnostics, and why it failed.
    summary         text        NOT NULL DEFAULT '',
    changes         jsonb       NOT NULL DEFAULT '[]',
    warnings        jsonb       NOT NULL DEFAULT '[]',
    error_code      text        NOT NULL DEFAULT '',
    error_message   text        NOT NULL DEFAULT '',
    diagnostics     jsonb       NOT NULL DEFAULT '[]',
    -- accepted lists the changes a person accepted.
    accepted        integer[]   NOT NULL DEFAULT '{}',

    created_at      timestamptz NOT NULL DEFAULT now(),
    started_at      timestamptz,
    finished_at     timestamptz,
    decided_at      timestamptz,
    expires_at      timestamptz NOT NULL,
    CONSTRAINT ai_proposals_status CHECK (status IN
        ('queued', 'running', 'ready', 'failed', 'cancelled', 'applied', 'rejected', 'replaced')),
    CONSTRAINT ai_proposals_lease CHECK ((status = 'running') = (lease_until IS NOT NULL))
);
CREATE INDEX ai_proposals_app ON ai_proposals (app_id, created_at DESC, id DESC);
CREATE INDEX ai_proposals_active ON ai_proposals (organization_id, user_id) WHERE status IN ('queued', 'running');
CREATE INDEX ai_proposals_user ON ai_proposals (organization_id, user_id, created_at DESC);
CREATE INDEX ai_proposals_expired ON ai_proposals (organization_id, expires_at);
SELECT plux_tenant_policy('ai_proposals');
SELECT plux_app_policy('ai_proposals');

-- The answers of the provider while a request runs, so that a process that
-- takes over does not ask for them again. Deleted when the request ends
-- (AI-043).
CREATE TABLE ai_answers (
    proposal_id     uuid    NOT NULL REFERENCES ai_proposals (id) ON DELETE CASCADE,
    organization_id uuid    NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    sequence        integer NOT NULL,
    answer          jsonb   NOT NULL,
    PRIMARY KEY (proposal_id, sequence)
);
SELECT plux_tenant_policy('ai_answers');

-- What a person used on a day (UTC), by task and model (AI-041). The quotas
-- are read from it, and Admin shows it.
CREATE TABLE ai_usage (
    organization_id uuid    NOT NULL REFERENCES organizations (id) ON DELETE CASCADE,
    day             date    NOT NULL,
    user_id         uuid    NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    task            text    NOT NULL,
    provider        text    NOT NULL,
    model           text    NOT NULL,
    requests        bigint  NOT NULL DEFAULT 0,
    calls           bigint  NOT NULL DEFAULT 0,
    input_tokens    bigint  NOT NULL DEFAULT 0,
    output_tokens   bigint  NOT NULL DEFAULT 0,
    cached_tokens   bigint  NOT NULL DEFAULT 0,
    PRIMARY KEY (organization_id, day, user_id, task, provider, model)
);
SELECT plux_tenant_policy('ai_usage');

-- The proposal a snapshot of a draft came from, so that history shows the
-- change as made with AI (AI-005). It is no reference: the snapshot is kept
-- longer than the proposal.
ALTER TABLE snapshots ADD COLUMN proposal_id uuid;
