SELECT CASE WHEN sha256(decode($1, 'base64')) = $2
    THEN convert_from(decode($1, 'base64'), 'UTF8') END
LIMIT 1
