-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('id', a.id, 'kind', a.kind, 'party', a.party_id,
    'phoneHash', encode(a.phone_hash, 'hex'), 'masked', a.phone_masked,
    'device', a.device, 'country', a.country, 'level', a.target_level, 'journey', a.journey_code,
    'journeyVersion', a.journey_version, 'state', a.state, 'reason', a.reason, 'channel', a.channel,
    'screening', a.screening, 'twoPerson', a.two_person, 'identity', encode(a.identity_hash, 'hex'),
    'token', encode(a.token_hash, 'hex'), 'pin', a.pin_set, 'registered', a.device_registered,
    'decidedBy', a.decided_by, 'wallet', a.wallet_ref, 'levelSet', a.level_set,
    'reviewDue', (extract(epoch FROM a.review_due_at) * 1000)::bigint, 'queued', a.queued, 'purged', a.purged,
    'created', (extract(epoch FROM a.created_at) * 1000)::bigint, 'updated', (extract(epoch FROM a.updated_at) * 1000)::bigint,
    'expires', (extract(epoch FROM a.expires_at) * 1000)::bigint, 'expired', a.expires_at <= transaction_timestamp()
        OR coalesce(a.handover_until <= transaction_timestamp() AND NOT a.pin_set, false),
    'assistedBy', a.assisted_by, 'outlet', a.outlet,
    'bank', encode(a.bank_ref, 'hex'), 'acting', a.acting_party,
    'late', coalesce(a.review_due_at <= transaction_timestamp(), false), 'version', a.version)::text
FROM onboarding.application AS a WHERE a.id = ANY($1) ORDER BY a.id FOR UPDATE
