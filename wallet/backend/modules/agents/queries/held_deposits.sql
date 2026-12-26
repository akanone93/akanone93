SELECT a.row_id, a.party_id, a.deposit_wallet_id FROM agents.agent AS a
WHERE a.row_id > $1 AND a.state = 'terminating' AND a.deposit_wallet_id IS NOT NULL
    AND a.deposit_returned_at IS NULL
ORDER BY a.row_id
LIMIT $2
