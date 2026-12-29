SELECT a.id, a.action, a.subject_id, a.party_id, a.class, a.preparer, a.key, a.reason, a.change_id, a.subject_mark, a.state
FROM operations.action AS a WHERE a.id = $1
LIMIT 1
