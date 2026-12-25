SELECT d.passed AND d.checked_at > transaction_timestamp() - interval '25 hours'
FROM message.sender_domain AS d WHERE d.provider = $1
LIMIT 1
