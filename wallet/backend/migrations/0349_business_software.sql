-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What is still to be told of orders (BUS-021, BUS-023), and company software (BUS-100 to
-- BUS-102). The role of the module reads; everything changes through the functions here.

CREATE TABLE business.order_notice (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id text NOT NULL REFERENCES business.account (id),
    kind text NOT NULL CHECK (kind IN ('returned', 'mandates')),
    order_ids text[] NOT NULL CHECK (cardinality(order_ids) > 0),
    party_ids text[] NOT NULL,
    told boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX order_notice_open ON business.order_notice (id) WHERE NOT told;
SELECT kit.keep('business.order_notice', 'state');
REVOKE INSERT, UPDATE, DELETE ON business.order_notice FROM business_write;

-- Gives the notices that were not told yet and marks them, in one statement.
CREATE FUNCTION business.take_notices(p_limit integer) RETURNS jsonb
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT n.id FROM business.order_notice n WHERE NOT n.told ORDER BY n.id
        LIMIT p_limit FOR UPDATE SKIP LOCKED
    ), done AS (UPDATE business.order_notice n SET told = true FROM due WHERE n.id = due.id
        RETURNING n.account_id, n.kind, n.order_ids, n.party_ids)
    SELECT coalesce(jsonb_agg(jsonb_build_object('account', d.account_id, 'kind', d.kind,
        'orders', to_jsonb(d.order_ids), 'parties', to_jsonb(d.party_ids))), '[]')
    FROM done d;
$$;
REVOKE EXECUTE ON FUNCTION business.take_notices(integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION business.take_notices(integer) TO business_write;
-- The list of changes shows what proposed rules would have asked for (BUS-025).
GRANT EXECUTE ON FUNCTION business.try_rules(text, jsonb, jsonb, text) TO business_read;
