-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: AGPL-3.0-only

-- name: CreateAIProvider :one
INSERT INTO ai_providers (id, organization_id, key, name, base_url, secret, secret_hint, enabled, offered_to_all, offered_to)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
RETURNING *;

-- name: GetAIProvider :one
SELECT * FROM ai_providers WHERE id = $1;

-- name: ListAIProviders :many
-- An organisation's own providers and those it is offered, or, in the
-- installation scope, the installation's.
SELECT * FROM ai_providers
 WHERE organization_id IS NULL OR organization_id = sqlc.narg(organization_id)
 ORDER BY organization_id NULLS FIRST, key;

-- name: CountAIProviders :one
SELECT count(*)::bigint FROM ai_providers WHERE organization_id IS NOT DISTINCT FROM sqlc.narg(organization_id);

-- name: UpdateAIProvider :one
-- An empty secret keeps the stored one, unless clear_secret is set.
UPDATE ai_providers
   SET name = $2, base_url = $3, enabled = $4, offered_to_all = $5, offered_to = $6,
       secret = CASE WHEN sqlc.arg(clear_secret)::boolean THEN NULL ELSE COALESCE(sqlc.narg(secret), secret) END,
       secret_hint = CASE WHEN sqlc.arg(clear_secret)::boolean THEN ''
                          WHEN sqlc.narg(secret)::bytea IS NULL THEN secret_hint ELSE sqlc.arg(secret_hint)::text END,
       updated_at = now()
 WHERE id = $1
RETURNING *;

-- name: DeleteAIProvider :execrows
DELETE FROM ai_providers WHERE id = $1;

-- name: CreateAIModel :one
INSERT INTO ai_models (id, provider_id, organization_id, model, name, context_tokens)
VALUES ($1, $2, $3, $4, $5, $6)
RETURNING *;

-- name: GetAIModel :one
SELECT * FROM ai_models WHERE id = $1;

-- name: ListAIModels :many
-- The models of the providers ListAIProviders returns, in the order of a list.
SELECT * FROM ai_models
 WHERE organization_id IS NULL OR organization_id = sqlc.narg(organization_id)
 ORDER BY provider_id, model;

-- name: CountAIModels :one
SELECT count(*)::bigint FROM ai_models WHERE provider_id = $1;

-- name: UpdateAIModel :one
UPDATE ai_models SET name = $2, context_tokens = $3, updated_at = now() WHERE id = $1 RETURNING *;

-- name: DeleteAIModel :execrows
DELETE FROM ai_models WHERE id = $1;

-- name: StartAIModelTest :one
UPDATE ai_models SET test_status = 'testing', test_code = '', test_message = '', updated_at = now()
 WHERE id = $1 RETURNING *;

-- name: FinishAIModelTest :exec
UPDATE ai_models
   SET test_status = $2, test_code = $3, test_message = $4, profile = $5, tested_at = now(), updated_at = now()
 WHERE id = $1;

-- name: ResetAIModelTests :exec
-- A provider with another address or credential has not been tested yet.
UPDATE ai_models SET test_status = 'untested', test_code = '', test_message = '', profile = '{}', tested_at = NULL
 WHERE provider_id = $1;

-- name: SetAITaskModel :one
INSERT INTO ai_task_models (id, organization_id, task, model_id, fallback_model_id)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (COALESCE(organization_id, '00000000-0000-0000-0000-000000000000'::uuid), task)
DO UPDATE SET model_id = EXCLUDED.model_id, fallback_model_id = EXCLUDED.fallback_model_id, updated_at = now()
RETURNING *;

-- name: DeleteAITaskModel :execrows
DELETE FROM ai_task_models WHERE organization_id IS NOT DISTINCT FROM sqlc.narg(organization_id) AND task = $1;

-- name: ListAITaskModels :many
-- The installation's choices and those of one organisation.
SELECT * FROM ai_task_models
 WHERE organization_id IS NULL OR organization_id = sqlc.narg(organization_id)
 ORDER BY organization_id NULLS FIRST, task;

-- name: GetAIPolicy :one
SELECT * FROM ai_policies WHERE organization_id = $1;

-- name: SetAIPolicy :one
INSERT INTO ai_policies (organization_id, providers) VALUES ($1, $2)
ON CONFLICT (organization_id) DO UPDATE SET providers = EXCLUDED.providers, updated_at = now()
RETURNING *;

-- name: LockAIRequests :exec
-- One organisation's requests are admitted and started one after another, so
-- that counting them and adding one is a single step.
SELECT pg_advisory_xact_lock(hashtextextended('plux.ai:' || sqlc.arg(organization_id)::text, 0));

-- name: CreateAIProposal :one
INSERT INTO ai_proposals (id, organization_id, app_id, plugin_id, user_id, task, prompt, document, nodes, follows, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
RETURNING *;

-- name: GetAIProposal :one
SELECT * FROM ai_proposals WHERE id = $1;

-- name: GetAIProposalForUpdate :one
SELECT * FROM ai_proposals WHERE id = $1 FOR UPDATE;

-- name: ListAIProposals :many
-- Without the prompt's result: a list shows what was asked and how it went.
SELECT * FROM ai_proposals
 WHERE app_id = $1
   AND (sqlc.narg(user_id)::uuid IS NULL OR user_id = sqlc.narg(user_id))
   AND (sqlc.narg(before_time)::timestamptz IS NULL
        OR (created_at, id) < (sqlc.narg(before_time), sqlc.arg(before_id)::uuid))
 ORDER BY created_at DESC, id DESC
 LIMIT sqlc.arg(page_size);

-- name: CountAIRequests :one
-- What the limits are checked against. A run whose lease has passed counts
-- as waiting: its process is gone.
SELECT count(*) FILTER (WHERE status = 'running' AND lease_until > now())::bigint AS running,
       count(*) FILTER (WHERE status = 'running' AND lease_until > now() AND user_id = sqlc.arg(user_id))::bigint AS running_of_user,
       count(*) FILTER (WHERE status = 'queued' OR (status = 'running' AND lease_until <= now()))::bigint AS queued
  FROM ai_proposals WHERE organization_id = sqlc.arg(organization_id) AND status IN ('queued', 'running');

-- name: CountAIRequestsSince :one
SELECT count(*)::bigint FROM ai_proposals WHERE organization_id = $1 AND user_id = $2 AND created_at > $3;

-- name: ClaimAIProposal :one
-- Starts a request, or takes over one whose process is gone.
UPDATE ai_proposals
   SET status = 'running', attempts = attempts + 1, lease_until = now() + sqlc.arg(lease)::interval,
       started_at = COALESCE(started_at, now())
 WHERE id = $1 AND (status = 'queued' OR (status = 'running' AND lease_until <= now()))
RETURNING *;

-- name: RenewAIProposal :execrows
-- attempts tells one process from the next: a process that lost its lease
-- renews nothing.
UPDATE ai_proposals SET lease_until = now() + sqlc.arg(lease)::interval
 WHERE id = $1 AND status = 'running' AND attempts = $2;

-- name: ReleaseAIProposal :execrows
-- Gives a request back to the queue when its process stops.
UPDATE ai_proposals SET status = 'queued', lease_until = NULL
 WHERE id = $1 AND status = 'running' AND attempts = $2;

-- name: RequeueAIProposal :execrows
UPDATE ai_proposals SET status = 'queued', lease_until = NULL
 WHERE id = $1 AND status = 'running' AND lease_until <= now();

-- name: ListStaleAIProposals :many
-- Requests whose process is gone, and old ones that wait although nothing
-- else holds them up.
SELECT id FROM ai_proposals
 WHERE organization_id = $1
   AND ((status = 'running' AND lease_until <= now()) OR (status = 'queued' AND created_at < now() - interval '1 hour'))
 ORDER BY created_at LIMIT sqlc.arg(batch);

-- name: SetAIProposalDraft :exec
UPDATE ai_proposals SET draft = $2 WHERE id = $1;

-- name: AddAIProposalCall :exec
-- Counts a call while the request runs, so that a request that is cancelled
-- or changes its process still says who answered and what it took.
UPDATE ai_proposals
   SET provider = $2, model = $3, local = $4, calls = calls + 1, input_tokens = input_tokens + $5,
       output_tokens = output_tokens + $6, cached_tokens = cached_tokens + $7, estimated = estimated OR sqlc.arg(guessed)::boolean
 WHERE id = $1;

-- name: FinishAIProposal :one
UPDATE ai_proposals
   SET status = $3, lease_until = NULL, finished_at = now(), prompt_version = $4, repairs = $5,
       summary = $6, changes = $7, warnings = $8, error_code = $9, error_message = $10, diagnostics = $11
 WHERE id = $1 AND status = 'running' AND attempts = $2
RETURNING *;

-- name: CancelAIProposal :one
UPDATE ai_proposals SET status = 'cancelled', lease_until = NULL, finished_at = now()
 WHERE id = $1 AND status IN ('queued', 'running')
RETURNING *;

-- name: DecideAIProposal :one
UPDATE ai_proposals SET status = $2, accepted = $3, decided_at = now() WHERE id = $1 RETURNING *;

-- name: DeleteExpiredAIProposals :execrows
DELETE FROM ai_proposals WHERE id IN (
    SELECT p.id FROM ai_proposals p
     WHERE p.organization_id = $1 AND p.expires_at <= now()
     ORDER BY p.expires_at LIMIT sqlc.arg(batch));

-- name: AddAIAnswer :exec
INSERT INTO ai_answers (proposal_id, organization_id, sequence, answer) VALUES ($1, $2, $3, $4)
ON CONFLICT (proposal_id, sequence) DO UPDATE SET answer = EXCLUDED.answer;

-- name: ListAIAnswers :many
SELECT answer FROM ai_answers WHERE proposal_id = $1 ORDER BY sequence;

-- name: DeleteAIAnswers :exec
DELETE FROM ai_answers WHERE proposal_id = $1;

-- name: AddAIUsage :exec
INSERT INTO ai_usage (organization_id, day, user_id, task, provider, model, requests, calls, input_tokens, output_tokens, cached_tokens)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
ON CONFLICT (organization_id, day, user_id, task, provider, model) DO UPDATE
   SET requests = ai_usage.requests + EXCLUDED.requests, calls = ai_usage.calls + EXCLUDED.calls,
       input_tokens = ai_usage.input_tokens + EXCLUDED.input_tokens,
       output_tokens = ai_usage.output_tokens + EXCLUDED.output_tokens,
       cached_tokens = ai_usage.cached_tokens + EXCLUDED.cached_tokens;

-- name: AITokensUsed :one
-- The tokens of a person today and of the organisation this month.
SELECT COALESCE(sum(input_tokens + output_tokens) FILTER (WHERE user_id = sqlc.arg(user_id) AND day = sqlc.arg(today)), 0)::bigint AS of_user,
       COALESCE(sum(input_tokens + output_tokens), 0)::bigint AS of_organization
  FROM ai_usage
 WHERE organization_id = sqlc.arg(organization_id)
   AND day >= date_trunc('month', sqlc.arg(today)::date)::date AND day <= sqlc.arg(today);

-- name: TotalAIUsage :one
-- What was used between two days, of one person or of everybody.
SELECT COALESCE(sum(requests), 0)::bigint AS requests, COALESCE(sum(calls), 0)::bigint AS calls,
       COALESCE(sum(input_tokens), 0)::bigint AS input_tokens, COALESCE(sum(output_tokens), 0)::bigint AS output_tokens,
       COALESCE(sum(cached_tokens), 0)::bigint AS cached_tokens
  FROM ai_usage
 WHERE organization_id = $1 AND day >= sqlc.arg(from_day) AND day <= sqlc.arg(to_day)
   AND (sqlc.narg(user_id)::uuid IS NULL OR user_id = sqlc.narg(user_id));

-- name: ListAIUsage :many
-- What was used between two days, by person, task and model.
SELECT u.user_id, p.display_name, u.task, u.provider, u.model,
       sum(u.requests)::bigint AS requests, sum(u.calls)::bigint AS calls,
       sum(u.input_tokens)::bigint AS input_tokens, sum(u.output_tokens)::bigint AS output_tokens,
       sum(u.cached_tokens)::bigint AS cached_tokens
  FROM ai_usage u JOIN users p ON p.id = u.user_id
 WHERE u.organization_id = $1 AND u.day >= sqlc.arg(from_day) AND u.day <= sqlc.arg(to_day)
   AND (sqlc.narg(user_id)::uuid IS NULL OR u.user_id = sqlc.narg(user_id))
 GROUP BY u.user_id, p.display_name, u.task, u.provider, u.model
 ORDER BY sum(u.input_tokens + u.output_tokens) DESC, u.user_id, u.task, u.provider, u.model
 LIMIT sqlc.arg(page_size);

-- name: IsUserActive :one
-- A request runs after its person has gone: a disabled account asks for
-- nothing any more.
SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND disabled_at IS NULL)::boolean;
