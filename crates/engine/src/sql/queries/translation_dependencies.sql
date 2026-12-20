SELECT t.source_instance,
       t.stbl_key_hash,
       s.text,
       p.relative_path
FROM translation_dependencies t
    LEFT JOIN string_table s ON t.stbl_key_hash = s.key_hash
    LEFT JOIN packages p ON s.package_id = p.package_id
WHERE t.source_instance = ?