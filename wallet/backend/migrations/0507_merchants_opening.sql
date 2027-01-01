-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a wallet of a merchant is opened on (wallets.md §15.1): the two of the staff who approved
-- the contract or decided the application, else the application or the merchant whose terms the
-- person has accepted.
CREATE OR REPLACE FUNCTION merchants.facts(merchant text) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('merchantId', m.id, 'partyId', m.party_id,
        'state', m.state, 'walletId', m.wallet_id, 'currency', m.currency, 'timing', m.timing,
        'applicationId', m.application_id, 'items', merchants.open_items(m.row_id),
        'opening', CASE WHEN cardinality(m.contract_approved_by) = 2
                THEN to_jsonb(m.contract_approved_by)
            WHEN cardinality(m.decided_by) = 2 THEN to_jsonb(m.decided_by)
            ELSE jsonb_build_array(COALESCE(m.application_id, m.id)) END,
        'seen', COALESCE((SELECT max(p.row_id) FROM merchants.payment AS p
            WHERE p.merchant_row = m.row_id), 0)))
    FROM merchants.merchant AS m WHERE m.id = merchant OR m.row_id = (
        SELECT s.merchant_row FROM merchants.shop AS s WHERE s.id = merchant)
$$;
