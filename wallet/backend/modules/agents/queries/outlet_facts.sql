-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.row_id, a.party_id, a.state, o.state, a.class_code,
    (SELECT array_to_string(s.rights, ',') FROM agents.assistant AS s
        WHERE s.outlet_id = o.outlet_id AND s.party_id = $2 AND s.active),
    o.float_wallet_id, o.location::text,
    coalesce(a.training_due_at < clock_timestamp(), false), o.ussd_phone_ref
FROM agents.outlet AS o JOIN agents.agent AS a ON a.row_id = o.agent_row
WHERE o.outlet_id = $1
LIMIT 1
