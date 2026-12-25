SET preserve_insertion_order = false;
SET checkpoint_threshold = '512MB';

CREATE TABLE settings (
    key VARCHAR PRIMARY KEY,
    value VARCHAR NOT NULL
);

CREATE TABLE addons (
    addon_id UINTEGER PRIMARY KEY,
    code VARCHAR NOT NULL UNIQUE,
    name VARCHAR NOT NULL
);

CREATE TABLE packages (
    package_id UINTEGER PRIMARY KEY,
    relative_path VARCHAR NOT NULL UNIQUE,
    addon_id UINTEGER NOT NULL
);

CREATE TABLE string_table (
    key_hash UINTEGER NOT NULL,
    text VARCHAR NOT NULL,
    package_id UINTEGER NOT NULL
);

CREATE TABLE instance_types (
    instance_type_id UTINYINT PRIMARY KEY,
    name VARCHAR NOT NULL UNIQUE
);

CREATE TABLE class_names (
    class_name_id USMALLINT PRIMARY KEY,
    name VARCHAR NOT NULL UNIQUE
);

CREATE TABLE xml_names (
    instance UBIGINT NOT NULL,
    name VARCHAR NOT NULL,
    class_name_id USMALLINT NOT NULL,
    instance_type_id UTINYINT NOT NULL,
    package_id UINTEGER NOT NULL
);

CREATE TABLE resource_dependencies (
    source_instance UBIGINT NOT NULL,
    target_instance UBIGINT NOT NULL,
);

CREATE TABLE translation_dependencies (
    source_instance UBIGINT NOT NULL,
    stbl_key_hash UINTEGER NOT NULL,
);