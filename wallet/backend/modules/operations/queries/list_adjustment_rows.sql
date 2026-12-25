SELECT a.id, a.preparer, a.reason_code, a.case_id, a.currency, a.amount, a.accounts, a.debits,
    a.amounts || a.before || a.after, a.parties, a.change_id, a.preview_hash, a.state,
    a.first_approver, a.movement_id,
    EXISTS (SELECT FROM operations.amount_entry AS e
        WHERE e.adjustment_id = a.id AND e.person_id = $1 AND e.equal)
FROM operations.adjustment AS a
WHERE ($2::text IS NULL OR a.state = $2) AND a.id > $3
ORDER BY a.id
LIMIT 51
