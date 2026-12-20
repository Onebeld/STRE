SELECT (SELECT COUNT(*) FROM packages),
       (SELECT COUNT(*) FROM xml_names),
       (SELECT COUNT(*) FROM class_names),
       (SELECT COUNT(*) FROM instance_types),
       (SELECT COUNT(*) FROM string_table),
       (SELECT COUNT(*) FROM resource_dependencies),
       (SELECT COUNT(*) FROM translation_dependencies)