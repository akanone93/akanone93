-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet SET public_name = coalesce($2, public_name),
    services = coalesce(string_to_array($3, ','), services),
    hours = coalesce($4::text::jsonb, hours), accessible = coalesce($5, accessible),
    languages = coalesce(string_to_array($6, ','), languages),
    cash_class = coalesce($7, cash_class)
WHERE outlet_id = $1 AND state <> 'closed' RETURNING outlet_id
