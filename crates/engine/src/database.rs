use crate::dbpf::package::Package;
use crate::errors::database::{DbError, Result};
pub use crate::utils::{FxBuildHasher, FxHashMap, FxHashSet, FxHasher};
use crate::utils::make_relative_package_path;
use duckdb::arrow::array::{
    ArrayRef, StringBuilder, UInt8Array, UInt16Array, UInt32Array, UInt64Array,
};
use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::{Connection, OptionalExt, Transaction, params};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const CREATE_DATABASE_SCHEMA: &str = include_str!("sql/create_database.sql");
const GET_COUNT_FROM_ALL_TABLES_QUERY: &str =
    include_str!("sql/queries/get_count_from_all_tables.sql");
const SET_SETTING_QUERY: &str = include_str!("sql/insert/set_setting.sql");
const XML_NAME_MAP_QUERY: &str = include_str!("sql/queries/xml_name_map.sql");
const FULL_XML_ENTRIES_QUERY: &str = include_str!("sql/queries/full_xml_entries.sql");
const XML_ENTRY_BY_INSTANCE_QUERY: &str = concat!(
    include_str!("sql/queries/full_xml_entries.sql"),
    "\nWHERE x.instance = ?"
);
const RESOURCE_DEPENDENCIES_QUERY: &str = include_str!("sql/queries/resource_dependencies.sql");
const INCOMING_RESOURCE_DEPENDENCIES_QUERY: &str =
    include_str!("sql/queries/incoming_resource_dependencies.sql");
const TRANSLATION_DEPENDENCIES_QUERY: &str =
    include_str!("sql/queries/translation_dependencies.sql");
const XML_NAME_AND_CLASS_QUERY: &str = include_str!("sql/queries/xml_name_and_class.sql");

/// String Table (`STBL`) resource type (`0x220557DA`).
pub const STBL_RESOURCE_TYPE: u32 = 0x2205_57DA;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DbTable {
    Settings = 0,
    Packages = 1,
    XmlNames = 2,
    ClassNames = 3,
    InstanceTypes = 4,
    StringTable = 5,
    ResourceDependencies = 6,
    TranslationDependencies = 7,
    Addons = 8,
}

impl DbTable {
    #[must_use]
    pub const fn as_sql_table_name(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Packages => "packages",
            Self::XmlNames => "xml_names",
            Self::ClassNames => "class_names",
            Self::InstanceTypes => "instance_types",
            Self::StringTable => "string_table",
            Self::ResourceDependencies => "resource_dependencies",
            Self::TranslationDependencies => "translation_dependencies",
            Self::Addons => "addons",
        }
    }

    pub fn from_name(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "settings" => Ok(Self::Settings),
            "packages" => Ok(Self::Packages),
            "xml_names" | "resources" => Ok(Self::XmlNames),
            "class_names" | "classes" => Ok(Self::ClassNames),
            "instance_types" | "types" => Ok(Self::InstanceTypes),
            "string_table" | "stbl" | "strings" => Ok(Self::StringTable),
            "resource_dependencies" | "resource_deps" => Ok(Self::ResourceDependencies),
            "translation_dependencies" | "translation_deps" => Ok(Self::TranslationDependencies),
            "addons" => Ok(Self::Addons),
            other => Err(DbError::UnknownTableName(other.to_owned())),
        }
    }
}

impl TryFrom<u32> for DbTable {
    type Error = DbError;

    fn try_from(value: u32) -> Result<Self> {
        match value {
            0 => Ok(Self::Settings),
            1 => Ok(Self::Packages),
            2 => Ok(Self::XmlNames),
            3 => Ok(Self::ClassNames),
            4 => Ok(Self::InstanceTypes),
            5 => Ok(Self::StringTable),
            6 => Ok(Self::ResourceDependencies),
            7 => Ok(Self::TranslationDependencies),
            8 => Ok(Self::Addons),
            other => Err(DbError::UnknownTableName(format!("table_id={other}"))),
        }
    }
}

/// Summary statistics of the number of records in the DuckDB database tables.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseStats {
    /// Number of registered `.package` files in the `packages` table.
    pub packages_count: u64,
    /// Number of tuning and animation resources in the `xml_names` table.
    pub resources_count: u64,
    pub class_names_count: u64,
    pub instance_types_count: u64,
    /// Number of unique localization keys in the `string_table` table.
    pub stbl_strings_count: u64,
    /// Number of relationships between resources in the `resource_dependencies` table.
    pub resource_dependencies_count: u64,
    /// Number of resource relationships with translations in the `translation_dependencies` table.
    pub translation_dependencies_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMatchMode {
    /// Exact name match.
    Exact,
    /// Prefix match (`starts_with`).
    Prefix,
    /// Substring match (`contains`, default).
    #[default]
    Contains,
    /// Fuzzy match by Levenshtein distance (`levenshtein(name, query) <= max_distance`).
    Levenshtein,
    /// Combined match: substring match OR Levenshtein distance `<= max_distance`.
    ContainsOrLevenshtein,
    /// Jaro–Winkler similarity score (`jaro_winkler_similarity >= min_similarity`).
    JaroWinkler,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceSearchConfig {
    /// Search query matched against the resource name (`xml_names.name`).
    pub query: String,
    /// Match mode (`exact`, `prefix`, `contains`, `levenshtein`, `contains_or_levenshtein`, `jaro_winkler`).
    pub mode: SearchMatchMode,
    /// Case-sensitive matching (default `false`).
    pub case_sensitive: bool,
    /// Maximum Levenshtein distance (used for `Levenshtein` and `ContainsOrLevenshtein`, default `3`).
    pub max_levenshtein_distance: u32,
    /// Minimum Jaro–Winkler similarity threshold `0.0..=1.0` (default `0.85`).
    pub min_similarity: f64,
    /// Optional filter by class name (`class_names.name`, e.g. `"LootActions"`).
    pub class_filter: Option<String>,
    /// Optional filter by instance type (`instance_types.name`, e.g. `"action"`, `"trait"`).
    pub instance_type_filter: Option<String>,
    /// Maximum number of hits to return (`0` means unlimited, default `1000`).
    pub limit: usize,
}

impl Default for ResourceSearchConfig {
    fn default() -> Self {
        Self {
            query: String::new(),
            mode: SearchMatchMode::Contains,
            case_sensitive: false,
            max_levenshtein_distance: 3,
            min_similarity: 0.85,
            class_filter: None,
            instance_type_filter: None,
            limit: 1000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceSearchHit {
    pub instance: u64,
    pub name: String,
    pub class_name: String,
    pub instance_type: String,
    pub relative_package_path: String,
    /// Levenshtein distance to the search query (`0` = exact match).
    pub levenshtein_distance: i64,
    /// Similarity score (`0.0..=1.0`).
    pub similarity: f64,
}

/// Localization string record bound to its source package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StblStringRecord {
    pub key_hash: u32,
    pub text_start: u32,
    pub text_len: u32,
    pub package_id: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchXmlRecord {
    pub instance: u64,
    pub name_start: u32,
    pub name_len: u32,
    pub class_id: u16,
    pub instance_type_id: u8,
    pub package_id: u16,
}

/// Metadata about an indexed tuning or animation resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XmlNameEntry {
    pub instance: u64,
    pub name: String,
    pub class_name: String,
    pub instance_type: String,
    pub relative_package_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddonEntry {
    pub addon_id: u32,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceTypeEntry {
    pub instance_type_id: u8,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct TuningSearchFilter {
    /// Space-separated search terms; every term must appear in `xml_names.name` (case-insensitive).
    pub query: String,
    /// `None` means no filter (all resource groups); `Some(ids)` restricts to `instance_type_id IN ids`.
    pub instance_type_ids: Option<Vec<u8>>,
    /// `None` means no filter (all add-ons); `Some(ids)` restricts to `packages.addon_id IN ids`.
    pub addon_ids: Option<Vec<u32>>,
    /// Maximum number of hits (`0` means unlimited).
    pub limit: usize,
}

/// Directed reference between two tuning/animation resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ResourceDependency {
    pub source_instance: u64,
    pub target_instance: u64,
}

/// Reference from a tuning resource to an `STBL` translation key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TranslationDependency {
    pub source_instance: u64,
    pub stbl_key_hash: u32,
}

/// Resolved dependency between two resources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedResourceDependency {
    pub source_instance: u64,
    pub target_instance: u64,

    pub target_name: Option<String>,
    pub target_class: Option<String>,
    pub target_instance_type: Option<String>,
    pub target_package_path: Option<String>,
}

/// Resolved translation dependency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedTranslationDependency {
    pub source_instance: u64,
    pub stbl_key_hash: u32,
    pub translated_text: Option<String>,
    pub stbl_package_path: Option<String>,
}

/// Complete bundle of all dependencies for a resource identified by `instance`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceDependenciesBundle {
    pub instance: u64,
    pub resource: Option<XmlNameEntry>,
    /// Outgoing dependencies: resources referenced by this resource (`source_instance == instance`).
    pub outgoing_resources: Vec<ResolvedResourceDependency>,
    /// Incoming dependencies (back-references): resources that reference this resource (`target_instance == instance`).
    pub incoming_resources: Vec<ResolvedResourceDependency>,
    /// `STBL` translations referenced by this resource.
    pub translations: Vec<ResolvedTranslationDependency>,
}

#[inline]
fn intern_str<Id, F>(
    vec: &mut Vec<String>,
    map: &mut FxHashMap<String, Id>,
    value: &str,
    on_overflow: F,
) -> Result<Id>
where
    Id: Copy + TryFrom<usize>,
    F: FnOnce(String) -> DbError,
{
    if let Some(&id) = map.get(value) {
        return Ok(id);
    }
    let next_idx = vec.len();
    let id = Id::try_from(next_idx).map_err(|_| on_overflow(value.to_owned()))?;
    let owned = value.to_owned();
    map.insert(owned.clone(), id);
    vec.push(owned);
    Ok(id)
}

/// In-memory buffer accumulating extracted records for one or more packages before bulk insertion.
#[derive(Debug, Default, Clone)]
pub struct ExtractionBatch {
    pub current_package_path: String,
    current_package_id: u16,

    pub packages: Vec<String>,
    package_map: FxHashMap<String, u16>,

    pub class_names: Vec<String>,
    class_map: FxHashMap<String, u16>,

    pub instance_types: Vec<String>,
    instance_type_map: FxHashMap<String, u8>,

    pub string_arena: String,
    pub strings: Vec<StblStringRecord>,
    pub xml_names: Vec<BatchXmlRecord>,
    pub resource_deps: Vec<ResourceDependency>,
    pub translation_deps: Vec<TranslationDependency>,
}

impl ExtractionBatch {
    pub fn for_package(relative_package_path: impl Into<String>) -> Self {
        let rel = relative_package_path.into();
        let mut batch = Self::default();
        batch.set_current_package(rel);
        batch
    }

    #[must_use]
    pub fn from_paths(package_path: &Path, base_path: Option<&Path>) -> Self {
        Self::for_package(make_relative_package_path(package_path, base_path))
    }

    /// Sets the currently active package path (interning it in `self.packages`).
    pub fn set_current_package(&mut self, relative_package_path: String) {
        let id = self.intern_package(&relative_package_path).unwrap_or(0);
        self.current_package_path = relative_package_path;
        self.current_package_id = id;
    }

    #[inline]
    pub fn add_resource_dependencies_slice(&mut self, source_instance: u64, targets: &[u64]) {
        if !targets.is_empty() {
            self.resource_deps.reserve(targets.len());
            self.resource_deps.extend(
                targets
                    .iter()
                    .map(|&target_instance| ResourceDependency {
                        source_instance,
                        target_instance,
                    }),
            );
        }
    }

    #[inline]
    pub fn add_translation_dependencies_slice(
        &mut self,
        source_instance: u64,
        key_hashes: &[u32],
    ) {
        if !key_hashes.is_empty() {
            self.translation_deps.reserve(key_hashes.len());
            self.translation_deps.extend(
                key_hashes
                    .iter()
                    .map(|&stbl_key_hash| TranslationDependency {
                        source_instance,
                        stbl_key_hash,
                    }),
            );
        }
    }

    #[inline]
    fn intern_package(&mut self, pkg_path: &str) -> Result<u16> {
        intern_str(
            &mut self.packages,
            &mut self.package_map,
            pkg_path,
            DbError::PackageOverflow,
        )
    }

    #[inline]
    fn intern_class_name(&mut self, class_name: &str) -> Result<u16> {
        intern_str(
            &mut self.class_names,
            &mut self.class_map,
            class_name,
            DbError::ClassNameOverflow,
        )
    }

    #[inline]
    fn intern_instance_type(&mut self, instance_type: &str) -> Result<u8> {
        intern_str(
            &mut self.instance_types,
            &mut self.instance_type_map,
            instance_type,
            DbError::InstanceTypeOverflow,
        )
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    fn push_arena_str(&mut self, s: &str) -> (u32, u32) {
        let start = self.string_arena.len() as u32;
        self.string_arena.push_str(s);
        let len = (self.string_arena.len() as u32) - start;
        (start, len)
    }

    /// Returns a string slice from the batch arena by byte offset and length.
    #[inline]
    #[must_use]
    pub fn arena_slice(&self, start: u32, len: u32) -> &str {
        let s = start as usize;
        let e = s + (len as usize);
        &self.string_arena[s..e]
    }

    /// Reconstructs a full `XmlNameEntry` by its index in `self.xml_names`.
    #[must_use]
    pub fn get_xml_entry(&self, index: usize) -> Option<XmlNameEntry> {
        let rec = self.xml_names.get(index)?;
        Some(XmlNameEntry {
            instance: rec.instance,
            name: self.arena_slice(rec.name_start, rec.name_len).to_owned(),
            class_name: self
                .class_names
                .get(rec.class_id as usize)
                .cloned()
                .unwrap_or_default(),
            instance_type: self
                .instance_types
                .get(rec.instance_type_id as usize)
                .cloned()
                .unwrap_or_default(),
            relative_package_path: self
                .packages
                .get(rec.package_id as usize)
                .cloned()
                .unwrap_or_default(),
        })
    }

    /// Merges another `ExtractionBatch` into this one, rebasing `string_arena` offsets and local IDs.
    #[allow(clippy::cast_possible_truncation)]
    pub fn merge(&mut self, mut other: Self) -> Result<()> {
        if other.total_records() == 0 {
            return Ok(());
        }

        let arena_offset = self.string_arena.len() as u32;
        self.string_arena.push_str(&other.string_arena);

        let mut pkg_remap: Vec<u16> = Vec::with_capacity(other.packages.len());
        for pkg in &other.packages {
            pkg_remap.push(self.intern_package(pkg)?);
        }

        let mut class_remap: Vec<u16> = Vec::with_capacity(other.class_names.len());
        for cls in &other.class_names {
            class_remap.push(self.intern_class_name(cls)?);
        }

        let mut type_remap: Vec<u8> = Vec::with_capacity(other.instance_types.len());
        for it in &other.instance_types {
            type_remap.push(self.intern_instance_type(it)?);
        }

        self.strings.reserve(other.strings.len());
        for mut s in other.strings {
            s.text_start += arena_offset;
            s.package_id = pkg_remap.get(s.package_id as usize).copied().unwrap_or(0);
            self.strings.push(s);
        }

        self.xml_names.reserve(other.xml_names.len());
        for mut x in other.xml_names {
            x.name_start += arena_offset;
            x.class_id = class_remap.get(x.class_id as usize).copied().unwrap_or(0);
            x.instance_type_id = type_remap
                .get(x.instance_type_id as usize)
                .copied()
                .unwrap_or(0);
            x.package_id = pkg_remap.get(x.package_id as usize).copied().unwrap_or(0);
            self.xml_names.push(x);
        }

        self.resource_deps.append(&mut other.resource_deps);
        self.translation_deps.append(&mut other.translation_deps);
        Ok(())
    }

    #[must_use]
    pub fn total_records(&self) -> usize {
        self.strings.len()
            + self.xml_names.len()
            + self.resource_deps.len()
            + self.translation_deps.len()
    }

    #[inline]
    pub fn add_stbl_string(&mut self, key_hash: u32, text: &str) {
        let (text_start, text_len) = self.push_arena_str(text);
        self.strings.push(StblStringRecord {
            key_hash,
            text_start,
            text_len,
            package_id: self.current_package_id,
        });
    }

    /// Appends an STBL string from a raw UTF-8 byte slice, normalizing `\r\n` to `\n`.
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub fn add_stbl_bytes(&mut self, key_hash: u32, raw_bytes: &[u8]) {
        let start = self.string_arena.len() as u32;
        if !raw_bytes.is_empty() {
            let s = String::from_utf8_lossy(raw_bytes);
            if s.contains("\r\n") {
                for (i, part) in s.split("\r\n").enumerate() {
                    if i > 0 {
                        self.string_arena.push('\n');
                    }
                    self.string_arena.push_str(part);
                }
            } else {
                self.string_arena.push_str(&s);
            }
        }
        let len = (self.string_arena.len() as u32) - start;
        self.strings.push(StblStringRecord {
            key_hash,
            text_start: start,
            text_len: len,
            package_id: self.current_package_id,
        });
    }

    /// Appends a tuning resource record (`s`, `n`, `c`, `i`) into the batch arena.
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub fn add_xml_name_bytes(
        &mut self,
        n_bytes: &[u8],
        s_bytes: &[u8],
        c_bytes: Option<&[u8]>,
        i_bytes: Option<&[u8]>,
    ) -> Result<u64> {
        let instance = parse_u64_ascii(s_bytes).ok_or_else(|| {
            DbError::InvalidTuningInstance(String::from_utf8_lossy(s_bytes).into_owned())
        })?;

        let name_start = self.string_arena.len() as u32;
        let n_cow = String::from_utf8_lossy(n_bytes);
        if n_bytes.contains(&b'&')
            && let Ok(unescaped) = quick_xml::escape::unescape(&n_cow)
        {
            self.string_arena.push_str(&unescaped);
        } else {
            self.string_arena.push_str(&n_cow);
        }
        let name_len = (self.string_arena.len() as u32) - name_start;

        let class_str = match c_bytes {
            Some(c) if !c.is_empty() => String::from_utf8_lossy(c),
            _ => Cow::Borrowed(""),
        };
        let class_id = self.intern_class_name(&class_str)?;

        let instance_type_str = match i_bytes {
            Some(i) if !i.is_empty() => String::from_utf8_lossy(i),
            _ => Cow::Borrowed(""),
        };
        let instance_type_id = self.intern_instance_type(&instance_type_str)?;

        self.xml_names.push(BatchXmlRecord {
            instance,
            name_start,
            name_len,
            class_id,
            instance_type_id,
            package_id: self.current_package_id,
        });

        Ok(instance)
    }

    /// Appends a `JAZZ` resource record (`class_name = "JAZZ"`, `instance_type = "ASM"`).
    pub fn add_jazz_xml_name(&mut self, name: impl AsRef<str>, instance: u64) -> Result<()> {
        let (name_start, name_len) = self.push_arena_str(name.as_ref());
        let class_id = self.intern_class_name("JAZZ")?;
        let instance_type_id = self.intern_instance_type("ASM")?;

        self.xml_names.push(BatchXmlRecord {
            instance,
            name_start,
            name_len,
            class_id,
            instance_type_id,
            package_id: self.current_package_id,
        });
        Ok(())
    }

    #[inline]
    pub fn add_resource_dependency(&mut self, source_instance: u64, target_instance: u64) {
        self.resource_deps.push(ResourceDependency {
            source_instance,
            target_instance,
        });
    }

    #[inline]
    pub fn add_translation_dependency(&mut self, source_instance: u64, stbl_key_hash: u32) {
        self.translation_deps.push(TranslationDependency {
            source_instance,
            stbl_key_hash,
        });
    }
}

#[inline]
#[must_use]
pub fn parse_u64_ascii(bytes: &[u8]) -> Option<u64> {
    let slice = bytes.trim_ascii();
    if slice.is_empty() {
        return None;
    }
    let mut val: u64 = 0;
    for &b in slice {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val.checked_mul(10)?.checked_add(u64::from(b - b'0'))?;
    }
    Some(val)
}

/// Fast lookup trait for resolving `STBL` translations when rendering XML comments.
pub trait StringLookup {
    fn get_string(&self, key_hash: u32) -> Option<Cow<'_, str>>;
}

impl<S: std::hash::BuildHasher> StringLookup for HashMap<u32, String, S> {
    #[inline]
    fn get_string(&self, key_hash: u32) -> Option<Cow<'_, str>> {
        self.get(&key_hash).map(|s| Cow::Borrowed(s.as_str()))
    }
}

/// Fast lookup trait for resolving `XmlName` names and classes when rendering XML comments.
pub trait XmlNameLookup {
    fn get_xml_name_and_class(&self, instance: u64) -> Option<(Cow<'_, str>, Cow<'_, str>)>;
}

impl<S: std::hash::BuildHasher> XmlNameLookup for HashMap<u64, (String, String), S> {
    #[inline]
    fn get_xml_name_and_class(&self, instance: u64) -> Option<(Cow<'_, str>, Cow<'_, str>)> {
        self.get(&instance)
            .map(|(n, c)| (Cow::Borrowed(n.as_str()), Cow::Borrowed(c.as_str())))
    }
}

pub const SETTING_BASE_PATH: &str = "base_path";
pub const SETTING_GAME_VERSION: &str = "game_version";

#[must_use]
pub fn extract_addon_code(relative_path: &str) -> String {
    let normalized = relative_path.replace('\\', "/");
    let mut segments = normalized.split('/').filter(|part| !part.is_empty());
    let first = segments.next().unwrap_or("Data");

    if first.eq_ignore_ascii_case("Delta") {
        if let Some(second) = segments.next() {
            let upper = second.to_ascii_uppercase();
            if (upper.starts_with("EP")
                || upper.starts_with("GP")
                || upper.starts_with("SP")
                || upper.starts_with("FP"))
                && !second.ends_with(".package")
            {
                return upper;
            }
        }
        return "Data".to_string();
    }

    if first.eq_ignore_ascii_case("Data")
        || first.eq_ignore_ascii_case("BaseGame")
        || first.ends_with(".package")
    {
        "Data".to_string()
    } else {
        first.to_ascii_uppercase()
    }
}

#[must_use]
pub fn addon_display_name(code: &str) -> String {
    match code.to_ascii_uppercase().as_str() {
        "DATA" | "BASEGAME" | "DELTA" => "Base Game".to_string(),
        "FP01" => "Holiday Celebration Pack".to_string(),
        "EP01" => "Get to Work".to_string(),
        "EP02" => "Get Together".to_string(),
        "EP03" => "City Living".to_string(),
        "EP04" => "Cats & Dogs".to_string(),
        "EP05" => "Seasons".to_string(),
        "EP06" => "Get Famous".to_string(),
        "EP07" => "Island Living".to_string(),
        "EP08" => "Discover University".to_string(),
        "EP09" => "Eco Lifestyle".to_string(),
        "EP10" => "Snowy Escape".to_string(),
        "EP11" => "Cottage Living".to_string(),
        "EP12" => "High School Years".to_string(),
        "EP13" => "Growing Together".to_string(),
        "EP14" => "Horse Ranch".to_string(),
        "EP15" => "For Rent".to_string(),
        "EP16" => "Lovestruck".to_string(),
        "EP17" => "Life & Death".to_string(),
        "EP18" => "Businesses & Hobbies".to_string(),
        "GP01" => "Outdoor Retreat".to_string(),
        "GP02" => "Spa Day".to_string(),
        "GP03" => "Dine Out".to_string(),
        "GP04" => "Vampires".to_string(),
        "GP05" => "Parenthood".to_string(),
        "GP06" => "Jungle Adventure".to_string(),
        "GP07" => "StrangerVille".to_string(),
        "GP08" => "Realm of Magic".to_string(),
        "GP09" => "Star Wars: Journey to Batuu".to_string(),
        "GP10" => "Dream Home Decorator".to_string(),
        "GP11" => "My Wedding Stories".to_string(),
        "GP12" => "Werewolves".to_string(),
        "SP01" => "Luxury Party Stuff".to_string(),
        "SP02" => "Perfect Patio Stuff".to_string(),
        "SP03" => "Cool Kitchen Stuff".to_string(),
        "SP04" => "Spooky Stuff".to_string(),
        "SP05" => "Movie Hangout Stuff".to_string(),
        "SP06" => "Romantic Garden Stuff".to_string(),
        "SP07" => "Kids Room Stuff".to_string(),
        "SP08" => "Backyard Stuff".to_string(),
        "SP09" => "Vintage Glamour Stuff".to_string(),
        "SP10" => "Bowling Night Stuff".to_string(),
        "SP11" => "Fitness Stuff".to_string(),
        "SP12" => "Toddler Stuff".to_string(),
        "SP13" => "Laundry Day Stuff".to_string(),
        "SP14" => "My First Pet Stuff".to_string(),
        "SP15" => "Moschino Stuff".to_string(),
        "SP16" => "Tiny Living".to_string(),
        "SP17" => "Nifty Knitting".to_string(),
        "SP18" => "Paranormal Stuff".to_string(),
        "SP46" => "Home Chef Hustle Stuff".to_string(),
        "SP49" => "Crystal Creations Stuff".to_string(),
        _ => code.to_owned(),
    }
}

fn append_arrow_batch(
    tx: &Transaction<'_>,
    table: &str,
    fields: &[(&str, DataType)],
    columns: Vec<ArrayRef>,
) -> Result<()> {
    let schema = Arc::new(Schema::new(
        fields
            .iter()
            .map(|&(name, ref dt)| Field::new(name, dt.clone(), false))
            .collect::<Vec<_>>(),
    ));
    let rb = RecordBatch::try_new(schema, columns)?;
    let mut appender = tx.appender(table)?;
    appender.append_record_batch(rb)?;
    appender.flush()?;
    Ok(())
}

/// Remaps a per-batch local dictionary (`batch_values`) into global dictionary IDs,
/// recording any newly assigned `(id, name)` entries.
fn remap_dictionary<Id, F>(
    global_map: &mut FxHashMap<String, Id>,
    batch_values: &[String],
    new_ids: &mut Vec<Id>,
    new_names: &mut StringBuilder,
    new_keys: &mut Vec<String>,
    on_overflow: F,
) -> Result<Vec<Id>>
where
    Id: Copy + TryFrom<usize>,
    F: Fn(String) -> DbError,
{
    let mut local_map = Vec::with_capacity(batch_values.len());
    for name in batch_values {
        let id = if let Some(&existing) = global_map.get(name.as_str()) {
            existing
        } else {
            let next_idx = global_map.len();
            let new_id = Id::try_from(next_idx).map_err(|_| on_overflow(name.clone()))?;
            global_map.insert(name.clone(), new_id);
            new_ids.push(new_id);
            new_names.append_value(name.as_str());
            new_keys.push(name.clone());
            new_id
        };
        local_map.push(id);
    }
    Ok(local_map)
}

/// DuckDB-backed repository for resource metadata, packages, settings, and dependencies.
pub struct ResourceDatabase {
    conn: Connection,
    seen_string_keys: FxHashSet<u32>,
    seen_xml_instances: FxHashSet<u64>,

    addon_ids: FxHashMap<String, u32>,
    next_addon_id: u32,
    package_ids: FxHashMap<String, u32>,
    next_package_id: u32,
    /// Cache of normalized `class_names` IDs.
    class_name_ids: FxHashMap<String, u16>,
    /// Cache of normalized `instance_types` IDs.
    instance_type_ids: FxHashMap<String, u8>,
}

impl ResourceDatabase {
    fn with_connection(conn: Connection) -> Self {
        Self {
            conn,
            seen_string_keys: FxHashSet::default(),
            seen_xml_instances: FxHashSet::default(),
            addon_ids: FxHashMap::default(),
            next_addon_id: 1,
            package_ids: FxHashMap::default(),
            next_package_id: 1,
            class_name_ids: FxHashMap::default(),
            instance_type_ids: FxHashMap::default(),
        }
    }

    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path)?;
        let mut db = Self::with_connection(conn);
        db.warm_dedup_sets()?;
        Ok(db)
    }

    pub fn create<P: AsRef<Path>>(path: P) -> Result<Self> {
        match std::fs::remove_file(path.as_ref()) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(DbError::Io(e)),
        }

        let conn = Connection::open(path)?;
        let db = Self::with_connection(conn);
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self::with_connection(conn);
        db.init_schema()?;
        Ok(db)
    }

    /// Initializes the DuckDB table schema with normalized lookup tables.
    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(CREATE_DATABASE_SCHEMA)?;
        Ok(())
    }

    /// Loads pre-existing keys and lookup tables from an on-disk database for deduplication across `flush_batches` calls.
    fn warm_dedup_sets(&mut self) -> Result<()> {
        {
            let mut stmt = self.conn.prepare("SELECT key_hash FROM string_table")?;
            self.seen_string_keys = stmt
                .query_map([], |row| row.get::<_, u32>(0))?
                .collect::<std::result::Result<FxHashSet<_>, _>>()?;
        }
        {
            let mut stmt = self.conn.prepare("SELECT instance FROM xml_names")?;
            self.seen_xml_instances = stmt
                .query_map([], |row| row.get::<_, u64>(0))?
                .collect::<std::result::Result<FxHashSet<_>, _>>()?;
        }
        {
            let mut stmt = self
                .conn
                .prepare("SELECT class_name_id, name FROM class_names")?;
            self.class_name_ids = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(1)?, row.get::<_, u16>(0)?))
                })?
                .collect::<std::result::Result<FxHashMap<_, _>, _>>()?;
        }
        {
            let mut stmt = self
                .conn
                .prepare("SELECT instance_type_id, name FROM instance_types")?;
            self.instance_type_ids = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(1)?, row.get::<_, u8>(0)?))
                })?
                .collect::<std::result::Result<FxHashMap<_, _>, _>>()?;
        }
        {
            let mut stmt = self
                .conn
                .prepare("SELECT addon_id, code FROM addons")?;
            let mut max_id = 0u32;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
            })?;
            for r in rows {
                let (id, code) = r?;
                if id > max_id {
                    max_id = id;
                }
                self.addon_ids.insert(code, id);
            }
            self.next_addon_id = max_id + 1;
        }
        {
            let mut stmt = self
                .conn
                .prepare("SELECT package_id, relative_path FROM packages")?;
            let mut max_id = 0u32;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
            })?;
            for r in rows {
                let (id, rel_path) = r?;
                if id > max_id {
                    max_id = id;
                }
                self.package_ids.insert(rel_path, id);
            }
            self.next_package_id = max_id + 1;
        }
        Ok(())
    }

    /// Returns summary statistics of record counts across all database tables.
    pub fn get_stats(&self) -> Result<DatabaseStats> {
        let stats = self
            .conn
            .query_row(GET_COUNT_FROM_ALL_TABLES_QUERY, [], |row| {
                Ok(DatabaseStats {
                    packages_count: row.get(0)?,
                    resources_count: row.get(1)?,
                    class_names_count: row.get(2)?,
                    instance_types_count: row.get(3)?,
                    stbl_strings_count: row.get(4)?,
                    resource_dependencies_count: row.get(5)?,
                    translation_dependencies_count: row.get(6)?,
                })
            })?;
        Ok(stats)
    }

    pub fn get_table_count(&self, table: DbTable) -> Result<u64> {
        let sql = format!("SELECT COUNT(*) FROM {}", table.as_sql_table_name());
        let count: u64 = self.conn.query_row(&sql, [], |row| row.get(0))?;
        Ok(count)
    }

    pub fn get_table_count_by_name(&self, table_name: &str) -> Result<u64> {
        let table = DbTable::from_name(table_name)?;
        self.get_table_count(table)
    }

    /// Returns the number of XML names in the database.
    pub fn get_xml_names_count(&self) -> Result<usize> {
        self.get_table_count(DbTable::XmlNames).map(|c| c as usize)
    }

    /// Returns the number of resource-to-resource dependencies in the database.
    pub fn get_resource_dependencies_count(&self) -> Result<usize> {
        self.get_table_count(DbTable::ResourceDependencies).map(|c| c as usize)
    }

    /// Sets a key-value entry in the `settings` table.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(SET_SETTING_QUERY, params![key, value])?;
        Ok(())
    }

    /// Retrieves a setting value by key from the `settings` table.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let val = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?",
                params![key],
                |row| row.get(0),
            )
            .optional()?;

        Ok(val)
    }

    /// Stores the base path to the game folder in the database.
    pub fn set_base_path<P: AsRef<Path>>(&self, base_path: P) -> Result<()> {
        let normalized = base_path.as_ref().to_string_lossy().replace('\\', "/");
        self.set_setting(SETTING_BASE_PATH, &normalized)
    }

    /// Retrieves the base path to the game folder from the database.
    pub fn get_base_path(&self) -> Result<Option<PathBuf>> {
        Ok(self.get_setting(SETTING_BASE_PATH)?.map(PathBuf::from))
    }

    /// Stores the indexed game version in the database.
    pub fn set_game_version(&self, version: &str) -> Result<()> {
        self.set_setting(SETTING_GAME_VERSION, version)
    }

    /// Retrieves the indexed game version from the database.
    pub fn get_game_version(&self) -> Result<Option<String>> {
        self.get_setting(SETTING_GAME_VERSION)
    }

    pub fn relative_path_for<P: AsRef<Path>>(&self, package_path: P) -> Result<String> {
        let base = self.get_base_path()?;
        Ok(make_relative_package_path(
            package_path.as_ref(),
            base.as_deref(),
        ))
    }

    pub fn get_all_dependencies_by_id(
        &self,
        instance: u64,
        include_incoming: bool,
    ) -> Result<ResourceDependenciesBundle> {
        let resource = self.get_xml_entry_by_instance(instance)?;
        let outgoing_resources = self.find_resource_dependencies(instance)?;
        let incoming_resources = if include_incoming {
            self.find_incoming_resource_dependencies(instance)?
        } else {
            Vec::new()
        };
        let translations = self.find_translation_dependencies(instance)?;

        Ok(ResourceDependenciesBundle {
            instance,
            resource,
            outgoing_resources,
            incoming_resources,
            translations,
        })
    }

    pub fn resolve_package_full_path(&self, package_id: u32) -> Result<Option<PathBuf>> {
        let rel_path: Option<String> = self
            .conn
            .query_row(
                "SELECT relative_path FROM packages WHERE package_id = ?",
                params![package_id],
                |row| row.get(0),
            )
            .optional()?;

        let Some(rel) = rel_path else {
            return Ok(None);
        };

        self.resolve_relative_package_path(&rel).map(Some)
    }

    pub fn resolve_relative_package_path(&self, relative_path: &str) -> Result<PathBuf> {
        if let Some(base) = self.get_base_path()? {
            Ok(base.join(relative_path))
        } else {
            Ok(PathBuf::from(relative_path))
        }
    }

    pub fn get_xml_entry_by_instance(&self, instance: u64) -> Result<Option<XmlNameEntry>> {
        let entry = self
            .conn
            .query_row(XML_ENTRY_BY_INSTANCE_QUERY, params![instance], |row| {
                Ok(XmlNameEntry {
                    instance: row.get(0)?,
                    name: row.get(1)?,
                    class_name: row.get(2)?,
                    instance_type: row.get(3)?,
                    relative_package_path: row.get(4)?,
                })
            })
            .optional()?;
        Ok(entry)
    }

    pub fn search_resources_by_name(
        &self,
        config: &ResourceSearchConfig,
    ) -> Result<Vec<ResourceSearchHit>> {
        let max_dist = i64::from(config.max_levenshtein_distance);
        let min_sim = config.min_similarity;

        let name_expr = if config.case_sensitive {
            "x.name"
        } else {
            "LOWER(x.name)"
        };
        let query_norm = if config.case_sensitive {
            config.query.trim().to_owned()
        } else {
            config.query.trim().to_lowercase()
        };

        let (match_predicate, lev_select, jw_select, order_by) = match config.mode {
            SearchMatchMode::Exact => (
                "x.name_norm = ?1",
                "0::BIGINT AS lev_dist",
                "1.0::DOUBLE AS jw_sim",
                "x.instance ASC",
            ),
            SearchMatchMode::Prefix => (
                "starts_with(x.name_norm, ?1)",
                "0::BIGINT AS lev_dist",
                "1.0::DOUBLE AS jw_sim",
                "length(x.name) ASC, x.instance ASC",
            ),
            SearchMatchMode::Contains => (
                "contains(x.name_norm, ?1)",
                "CASE WHEN x.name_norm = ?1 THEN 0::BIGINT ELSE 1::BIGINT END AS lev_dist",
                "1.0::DOUBLE AS jw_sim",
                "CASE WHEN x.name_norm = ?1 THEN 0 WHEN starts_with(x.name_norm, ?1) THEN 1 ELSE 2 END ASC, length(x.name) ASC, x.instance ASC",
            ),
            SearchMatchMode::Levenshtein => (
                "levenshtein(x.name_norm, ?1) <= ?2",
                "levenshtein(x.name_norm, ?1) AS lev_dist",
                "0.0::DOUBLE AS jw_sim",
                "lev_dist ASC, length(x.name) ASC, x.instance ASC",
            ),
            SearchMatchMode::ContainsOrLevenshtein => (
                "(contains(x.name_norm, ?1) OR levenshtein(x.name_norm, ?1) <= ?2)",
                "levenshtein(x.name_norm, ?1) AS lev_dist",
                "0.0::DOUBLE AS jw_sim",
                "CASE WHEN x.name_norm = ?1 THEN 0 WHEN starts_with(x.name_norm, ?1) THEN 1 WHEN contains(x.name_norm, ?1) THEN 2 ELSE 3 END ASC, lev_dist ASC, length(x.name) ASC, x.instance ASC",
            ),
            SearchMatchMode::JaroWinkler => (
                "jaro_winkler_similarity(x.name_norm, ?1) >= ?3",
                "0::BIGINT AS lev_dist",
                "jaro_winkler_similarity(x.name_norm, ?1) AS jw_sim",
                "jw_sim DESC, length(x.name) ASC, x.instance ASC",
            ),
        };

        let limit_clause = if config.limit > 0 {
            format!("LIMIT {}", config.limit)
        } else {
            String::new()
        };

        let sql = format!(
            "WITH matched AS (
                SELECT
                    x.instance,
                    x.name,
                    x.class_name_id,
                    x.instance_type_id,
                    x.package_id,
                    {lev_select},
                    {jw_select}
                FROM (
                    SELECT
                        instance,
                        name,
                        {name_expr} AS name_norm,
                        class_name_id,
                        instance_type_id,
                        package_id
                    FROM xml_names
                ) x
                LEFT JOIN class_names c ON x.class_name_id = c.class_name_id
                LEFT JOIN instance_types it ON x.instance_type_id = it.instance_type_id
                WHERE (?4 = '' OR LOWER(COALESCE(c.name, '')) = LOWER(?4))
                  AND (?5 = '' OR LOWER(COALESCE(it.name, '')) = LOWER(?5))
                  AND {match_predicate}
                ORDER BY {order_by}
                {limit_clause}
            )
            SELECT
                m.instance,
                m.name,
                COALESCE(c.name, '') AS class_name,
                COALESCE(it.name, '') AS instance_type,
                COALESCE(p.relative_path, '') AS relative_path,
                m.lev_dist,
                m.jw_sim
            FROM matched m
            LEFT JOIN class_names c ON m.class_name_id = c.class_name_id
            LEFT JOIN instance_types it ON m.instance_type_id = it.instance_type_id
            LEFT JOIN packages p ON m.package_id = p.package_id
            ORDER BY {order_by}"
        );

        let class_filter = config.class_filter.as_deref().unwrap_or("").trim();
        let type_filter = config.instance_type_filter.as_deref().unwrap_or("").trim();

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![query_norm, max_dist, min_sim, class_filter, type_filter],
            |row| {
                Ok(ResourceSearchHit {
                    instance: row.get(0)?,
                    name: row.get(1)?,
                    class_name: row.get(2)?,
                    instance_type: row.get(3)?,
                    relative_package_path: row.get(4)?,
                    levenshtein_distance: row.get(5)?,
                    similarity: row.get(6)?,
                })
            },
        )?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(DbError::from)
    }

    /// Extracts all `STBL` resources from a package into `ExtractionBatch`.
    #[allow(clippy::cast_possible_truncation)]
    pub fn extract_stbl_from_package<R: Read + Seek>(
        pkg: &mut Package<R>,
        batch: &mut ExtractionBatch,
    ) -> Result<usize> {
        let stbl_resources: Vec<_> = pkg
            .resources()
            .iter()
            .filter(|r| !r.is_deleted() && r.resource_type == STBL_RESOURCE_TYPE)
            .copied()
            .collect();

        let mut added_count = 0usize;

        for resource in stbl_resources {
            let data = pkg.get_resource_data(&resource)?;
            if data.len() < 21 {
                continue;
            }

            if &data[0..4] != b"STBL" {
                return Err(DbError::InvalidStblMagic);
            }

            let version = u16::from_le_bytes([data[4], data[5]]);
            if version != 5 {
                return Err(DbError::UnsupportedStblVersion(version));
            }

            let num_entries = u64::from_le_bytes(data[7..15].try_into().unwrap()) as usize;
            let total_str_bytes = u32::from_le_bytes(data[17..21].try_into().unwrap()) as usize;

            batch.strings.reserve(num_entries.min(data.len() / 7));
            batch.string_arena.reserve(total_str_bytes.min(data.len()));

            let mut idx = 21usize;
            for _ in 0..num_entries {
                let Some(header) = data.get(idx..idx + 7) else {
                    break;
                };
                let key_hash = u32::from_le_bytes(header[0..4].try_into().unwrap());
                let length = u16::from_le_bytes([header[5], header[6]]) as usize;
                idx += 7;

                let Some(str_bytes) = data.get(idx..idx + length) else {
                    break;
                };

                batch.add_stbl_bytes(key_hash, str_bytes);
                added_count += 1;
                idx += length;
            }
        }

        Ok(added_count)
    }

    /// Flushes a single `ExtractionBatch` into DuckDB.
    pub fn flush_batch(&mut self, batch: &ExtractionBatch) -> Result<()> {
        self.flush_batches(std::slice::from_ref(batch))
    }

    /// Bulk-loads a slice of `ExtractionBatch` records into DuckDB within a single transaction.
    ///
    /// In-memory deduplication sets and lookup maps are rolled back if the transaction fails.
    pub fn flush_batches(&mut self, batches: &[ExtractionBatch]) -> Result<()> {
        if batches.is_empty() {
            return Ok(());
        }

        let prev_next_addon_id = self.next_addon_id;
        let prev_next_package_id = self.next_package_id;
        let mut new_addon_codes: Vec<String> = Vec::new();
        let mut new_pkg_names: Vec<String> = Vec::new();
        let mut new_class_names_vec: Vec<String> = Vec::new();
        let mut new_type_names_vec: Vec<String> = Vec::new();
        let mut inserted_string_keys_array: Option<Arc<UInt32Array>> = None;
        let mut inserted_xml_instances_array: Option<Arc<UInt64Array>> = None;

        let res = self.flush_batches_inner(
            batches,
            &mut new_addon_codes,
            &mut new_pkg_names,
            &mut new_class_names_vec,
            &mut new_type_names_vec,
            &mut inserted_string_keys_array,
            &mut inserted_xml_instances_array,
        );

        if res.is_err() {
            self.next_addon_id = prev_next_addon_id;
            self.next_package_id = prev_next_package_id;
            for code in &new_addon_codes {
                self.addon_ids.remove(code);
            }
            for name in &new_pkg_names {
                self.package_ids.remove(name);
            }
            for name in &new_class_names_vec {
                self.class_name_ids.remove(name);
            }
            for name in &new_type_names_vec {
                self.instance_type_ids.remove(name);
            }
            if let Some(keys) = inserted_string_keys_array {
                for &k in keys.values() {
                    self.seen_string_keys.remove(&k);
                }
            }
            if let Some(instances) = inserted_xml_instances_array {
                for &inst in instances.values() {
                    self.seen_xml_instances.remove(&inst);
                }
            }
        }

        res
    }

    fn flush_batches_inner(
        &mut self,
        batches: &[ExtractionBatch],
        new_addon_codes: &mut Vec<String>,
        new_pkg_names: &mut Vec<String>,
        new_class_names_vec: &mut Vec<String>,
        new_type_names_vec: &mut Vec<String>,
        inserted_string_keys_array: &mut Option<Arc<UInt32Array>>,
        inserted_xml_instances_array: &mut Option<Arc<UInt64Array>>,
    ) -> Result<()> {
        let mut total_strings = 0usize;
        let mut total_xml = 0usize;
        let mut total_res_deps = 0usize;
        let mut total_trans_deps = 0usize;

        for b in batches {
            total_strings += b.strings.len();
            total_xml += b.xml_names.len();
            total_res_deps += b.resource_deps.len();
            total_trans_deps += b.translation_deps.len();
        }

        let (
            new_addon_ids,
            mut new_addon_code_builder,
            mut new_addon_name_builder,
            batch_pkg_maps,
            new_pkg_ids,
            mut new_pkg_paths,
            new_pkg_addon_ids,
        ) = self.prepare_package_remaps(batches, new_addon_codes, new_pkg_names);

        let tx = self.conn.transaction()?;

        if !new_addon_ids.is_empty() {
            append_arrow_batch(
                &tx,
                "addons",
                &[
                    ("addon_id", DataType::UInt32),
                    ("code", DataType::Utf8),
                    ("name", DataType::Utf8),
                ],
                vec![
                    Arc::new(UInt32Array::from(new_addon_ids)) as ArrayRef,
                    Arc::new(new_addon_code_builder.finish()) as ArrayRef,
                    Arc::new(new_addon_name_builder.finish()) as ArrayRef,
                ],
            )?;
        }

        if !new_pkg_ids.is_empty() {
            append_arrow_batch(
                &tx,
                "packages",
                &[
                    ("package_id", DataType::UInt32),
                    ("relative_path", DataType::Utf8),
                    ("addon_id", DataType::UInt32),
                ],
                vec![
                    Arc::new(UInt32Array::from(new_pkg_ids)) as ArrayRef,
                    Arc::new(new_pkg_paths.finish()) as ArrayRef,
                    Arc::new(UInt32Array::from(new_pkg_addon_ids)) as ArrayRef,
                ],
            )?;
        }

        if total_strings > 0 {
            *inserted_string_keys_array = Self::flush_strings_table(
                &tx,
                &mut self.seen_string_keys,
                batches,
                &batch_pkg_maps,
                total_strings,
            )?;
        }

        if total_xml > 0 {
            *inserted_xml_instances_array = Self::flush_xml_tables(
                &tx,
                &mut self.seen_xml_instances,
                &mut self.class_name_ids,
                &mut self.instance_type_ids,
                new_class_names_vec,
                new_type_names_vec,
                batches,
                &batch_pkg_maps,
                total_xml,
            )?;
        }

        if total_res_deps > 0 {
            Self::flush_resource_deps_table(&tx, batches, total_res_deps)?;
        }

        if total_trans_deps > 0 {
            Self::flush_translation_deps_table(&tx, batches, total_trans_deps)?;
        }

        tx.commit()?;
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    fn prepare_package_remaps(
        &mut self,
        batches: &[ExtractionBatch],
        new_addon_codes: &mut Vec<String>,
        new_pkg_names: &mut Vec<String>,
    ) -> (
        Vec<u32>,
        StringBuilder,
        StringBuilder,
        Vec<Vec<u32>>,
        Vec<u32>,
        StringBuilder,
        Vec<u32>,
    ) {
        let mut new_addon_ids: Vec<u32> = Vec::new();
        let mut new_addon_code_builder = StringBuilder::with_capacity(16, 128);
        let mut new_addon_name_builder = StringBuilder::with_capacity(16, 384);

        let mut new_pkg_ids: Vec<u32> = Vec::new();
        let mut new_pkg_paths = StringBuilder::with_capacity(batches.len(), batches.len() * 48);
        let mut new_pkg_addon_ids: Vec<u32> = Vec::new();
        let mut batch_pkg_maps: Vec<Vec<u32>> = Vec::with_capacity(batches.len());

        for b in batches {
            let mut local_map = Vec::with_capacity(b.packages.len());
            for rel_path in &b.packages {
                if rel_path.is_empty() {
                    local_map.push(0);
                    continue;
                }
                let id = if let Some(&existing) = self.package_ids.get(rel_path.as_str()) {
                    existing
                } else {
                    let addon_code = extract_addon_code(rel_path);
                    let addon_id = if let Some(&existing_addon) = self.addon_ids.get(&addon_code) {
                        existing_addon
                    } else {
                        let new_addon_id = self.next_addon_id;
                        self.next_addon_id += 1;
                        let addon_name = addon_display_name(&addon_code);
                        self.addon_ids.insert(addon_code.clone(), new_addon_id);
                        new_addon_ids.push(new_addon_id);
                        new_addon_code_builder.append_value(&addon_code);
                        new_addon_name_builder.append_value(&addon_name);
                        new_addon_codes.push(addon_code);
                        new_addon_id
                    };

                    let new_id = self.next_package_id;
                    self.next_package_id += 1;
                    self.package_ids.insert(rel_path.clone(), new_id);
                    new_pkg_ids.push(new_id);
                    new_pkg_paths.append_value(rel_path.as_str());
                    new_pkg_addon_ids.push(addon_id);
                    new_pkg_names.push(rel_path.clone());
                    new_id
                };
                local_map.push(id);
            }
            batch_pkg_maps.push(local_map);
        }

        (
            new_addon_ids,
            new_addon_code_builder,
            new_addon_name_builder,
            batch_pkg_maps,
            new_pkg_ids,
            new_pkg_paths,
            new_pkg_addon_ids,
        )
    }

    fn flush_strings_table(
        tx: &Transaction<'_>,
        seen_string_keys: &mut FxHashSet<u32>,
        batches: &[ExtractionBatch],
        batch_pkg_maps: &[Vec<u32>],
        total_strings: usize,
    ) -> Result<Option<Arc<UInt32Array>>> {
        seen_string_keys.reserve(total_strings);
        let mut inserted_string_keys: Vec<u32> = Vec::with_capacity(total_strings);
        let mut texts = StringBuilder::with_capacity(total_strings, total_strings * 48);
        let mut pkg_ids: Vec<u32> = Vec::with_capacity(total_strings);

        for (b, pkg_map) in batches.iter().zip(batch_pkg_maps.iter()) {
            for record in &b.strings {
                if seen_string_keys.insert(record.key_hash) {
                    let pkg_id = pkg_map.get(record.package_id as usize).copied().unwrap_or(0);
                    let text = b.arena_slice(record.text_start, record.text_len);
                    inserted_string_keys.push(record.key_hash);
                    texts.append_value(text);
                    pkg_ids.push(pkg_id);
                }
            }
        }

        if !inserted_string_keys.is_empty() {
            let keys_arr = Arc::new(UInt32Array::from(inserted_string_keys));
            append_arrow_batch(
                tx,
                "string_table",
                &[
                    ("key_hash", DataType::UInt32),
                    ("text", DataType::Utf8),
                    ("package_id", DataType::UInt32),
                ],
                vec![
                    Arc::clone(&keys_arr) as ArrayRef,
                    Arc::new(texts.finish()) as ArrayRef,
                    Arc::new(UInt32Array::from(pkg_ids)) as ArrayRef,
                ],
            )?;
            Ok(Some(keys_arr))
        } else {
            Ok(None)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn flush_xml_tables(
        tx: &Transaction<'_>,
        seen_xml_instances: &mut FxHashSet<u64>,
        class_name_ids: &mut FxHashMap<String, u16>,
        instance_type_ids: &mut FxHashMap<String, u8>,
        new_class_names_vec: &mut Vec<String>,
        new_type_names_vec: &mut Vec<String>,
        batches: &[ExtractionBatch],
        batch_pkg_maps: &[Vec<u32>],
        total_xml: usize,
    ) -> Result<Option<Arc<UInt64Array>>> {
        seen_xml_instances.reserve(total_xml);
        let mut inserted_xml_instances: Vec<u64> = Vec::with_capacity(total_xml);

        let mut new_class_ids: Vec<u16> = Vec::new();
        let mut new_class_names = StringBuilder::with_capacity(1024, 24 * 1024);

        let mut new_type_ids: Vec<u8> = Vec::new();
        let mut new_type_names = StringBuilder::with_capacity(160, 4 * 1024);

        let mut batch_class_maps: Vec<Vec<u16>> = Vec::with_capacity(batches.len());
        let mut batch_type_maps: Vec<Vec<u8>> = Vec::with_capacity(batches.len());

        for b in batches {
            let c_map = remap_dictionary(
                class_name_ids,
                &b.class_names,
                &mut new_class_ids,
                &mut new_class_names,
                new_class_names_vec,
                DbError::ClassNameOverflow,
            )?;
            batch_class_maps.push(c_map);

            let t_map = remap_dictionary(
                instance_type_ids,
                &b.instance_types,
                &mut new_type_ids,
                &mut new_type_names,
                new_type_names_vec,
                DbError::InstanceTypeOverflow,
            )?;
            batch_type_maps.push(t_map);
        }

        if !new_class_ids.is_empty() {
            append_arrow_batch(
                tx,
                "class_names",
                &[
                    ("class_name_id", DataType::UInt16),
                    ("name", DataType::Utf8),
                ],
                vec![
                    Arc::new(UInt16Array::from(new_class_ids)) as ArrayRef,
                    Arc::new(new_class_names.finish()) as ArrayRef,
                ],
            )?;
        }

        if !new_type_ids.is_empty() {
            append_arrow_batch(
                tx,
                "instance_types",
                &[
                    ("instance_type_id", DataType::UInt8),
                    ("name", DataType::Utf8),
                ],
                vec![
                    Arc::new(UInt8Array::from(new_type_ids)) as ArrayRef,
                    Arc::new(new_type_names.finish()) as ArrayRef,
                ],
            )?;
        }

        let mut xml_names = StringBuilder::with_capacity(total_xml, total_xml * 36);
        let mut xml_class_ids: Vec<u16> = Vec::with_capacity(total_xml);
        let mut xml_type_ids: Vec<u8> = Vec::with_capacity(total_xml);
        let mut xml_pkg_ids: Vec<u32> = Vec::with_capacity(total_xml);

        for (((b, pkg_map), c_map), t_map) in batches
            .iter()
            .zip(batch_pkg_maps.iter())
            .zip(batch_class_maps.iter())
            .zip(batch_type_maps.iter())
        {
            for entry in &b.xml_names {
                if seen_xml_instances.insert(entry.instance) {
                    let name = b.arena_slice(entry.name_start, entry.name_len);
                    inserted_xml_instances.push(entry.instance);
                    xml_names.append_value(name);
                    xml_class_ids.push(c_map[entry.class_id as usize]);
                    xml_type_ids.push(t_map[entry.instance_type_id as usize]);
                    xml_pkg_ids
                        .push(pkg_map.get(entry.package_id as usize).copied().unwrap_or(0));
                }
            }
        }

        if !inserted_xml_instances.is_empty() {
            let inst_arr = Arc::new(UInt64Array::from(inserted_xml_instances));
            append_arrow_batch(
                tx,
                "xml_names",
                &[
                    ("instance", DataType::UInt64),
                    ("name", DataType::Utf8),
                    ("class_name_id", DataType::UInt16),
                    ("instance_type_id", DataType::UInt8),
                    ("package_id", DataType::UInt32),
                ],
                vec![
                    Arc::clone(&inst_arr) as ArrayRef,
                    Arc::new(xml_names.finish()) as ArrayRef,
                    Arc::new(UInt16Array::from(xml_class_ids)) as ArrayRef,
                    Arc::new(UInt8Array::from(xml_type_ids)) as ArrayRef,
                    Arc::new(UInt32Array::from(xml_pkg_ids)) as ArrayRef,
                ],
            )?;
            Ok(Some(inst_arr))
        } else {
            Ok(None)
        }
    }

    fn flush_resource_deps_table(
        tx: &Transaction<'_>,
        batches: &[ExtractionBatch],
        total_res_deps: usize,
    ) -> Result<()> {
        let mut sources: Vec<u64> = Vec::with_capacity(total_res_deps);
        let mut targets: Vec<u64> = Vec::with_capacity(total_res_deps);

        for b in batches {
            for dep in &b.resource_deps {
                sources.push(dep.source_instance);
                targets.push(dep.target_instance);
            }
        }

        append_arrow_batch(
            tx,
            "resource_dependencies",
            &[
                ("source_instance", DataType::UInt64),
                ("target_instance", DataType::UInt64),
            ],
            vec![
                Arc::new(UInt64Array::from(sources)) as ArrayRef,
                Arc::new(UInt64Array::from(targets)) as ArrayRef,
            ],
        )
    }

    fn flush_translation_deps_table(
        tx: &Transaction<'_>,
        batches: &[ExtractionBatch],
        total_trans_deps: usize,
    ) -> Result<()> {
        let mut sources: Vec<u64> = Vec::with_capacity(total_trans_deps);
        let mut key_hashes: Vec<u32> = Vec::with_capacity(total_trans_deps);

        for b in batches {
            for dep in &b.translation_deps {
                sources.push(dep.source_instance);
                key_hashes.push(dep.stbl_key_hash);
            }
        }

        append_arrow_batch(
            tx,
            "translation_dependencies",
            &[
                ("source_instance", DataType::UInt64),
                ("stbl_key_hash", DataType::UInt32),
            ],
            vec![
                Arc::new(UInt64Array::from(sources)) as ArrayRef,
                Arc::new(UInt32Array::from(key_hashes)) as ArrayRef,
            ],
        )
    }

    pub fn load_string_map(&self) -> Result<FxHashMap<u32, String>> {
        let count = if self.seen_string_keys.is_empty() {
            self.get_count("SELECT COUNT(*) FROM string_table")
                .unwrap_or(0)
        } else {
            self.seen_string_keys.len()
        };
        let mut stmt = self
            .conn
            .prepare("SELECT key_hash, text FROM string_table")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut map = FxHashMap::with_capacity_and_hasher(count, FxBuildHasher::default());
        for row in rows {
            let (key_hash, text) = row?;
            map.insert(key_hash, text);
        }

        Ok(map)
    }

    pub fn load_xml_name_map(&self) -> Result<FxHashMap<u64, (String, String)>> {
        let count = if self.seen_xml_instances.is_empty() {
            self.get_xml_names_count().unwrap_or(0)
        } else {
            self.seen_xml_instances.len()
        };
        let mut stmt = self.conn.prepare(XML_NAME_MAP_QUERY)?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, u64>(0)?,
                (row.get::<_, String>(1)?, row.get::<_, String>(2)?),
            ))
        })?;

        let mut map = FxHashMap::with_capacity_and_hasher(count, FxBuildHasher::default());
        for row in rows {
            let (id, pair) = row?;
            map.insert(id, pair);
        }
        Ok(map)
    }

    pub fn load_full_xml_entries(&self) -> Result<FxHashMap<u64, XmlNameEntry>> {
        let count = if self.seen_xml_instances.is_empty() {
            self.get_xml_names_count().unwrap_or(0)
        } else {
            self.seen_xml_instances.len()
        };
        let mut stmt = self.conn.prepare(FULL_XML_ENTRIES_QUERY)?;
        let rows = stmt.query_map([], |row| {
            Ok(XmlNameEntry {
                instance: row.get(0)?,
                name: row.get(1)?,
                class_name: row.get(2)?,
                instance_type: row.get(3)?,
                relative_package_path: row.get(4)?,
            })
        })?;

        let mut map = FxHashMap::with_capacity_and_hasher(count, FxBuildHasher::default());
        for row in rows {
            let entry = row?;
            map.insert(entry.instance, entry);
        }
        Ok(map)
    }

    pub fn find_resource_dependencies(
        &self,
        source_instance: u64,
    ) -> Result<Vec<ResolvedResourceDependency>> {
        self.query_resource_dependencies(RESOURCE_DEPENDENCIES_QUERY, source_instance)
    }

    pub fn find_incoming_resource_dependencies(
        &self,
        target_instance: u64,
    ) -> Result<Vec<ResolvedResourceDependency>> {
        self.query_resource_dependencies(INCOMING_RESOURCE_DEPENDENCIES_QUERY, target_instance)
    }

    fn query_resource_dependencies(
        &self,
        sql: &str,
        instance: u64,
    ) -> Result<Vec<ResolvedResourceDependency>> {
        let mut stmt = self.conn.prepare(sql)?;

        let rows = stmt.query_map(params![instance], |row| {
            Ok(ResolvedResourceDependency {
                source_instance: row.get(0)?,
                target_instance: row.get(1)?,
                target_name: row.get(2)?,
                target_class: row.get(3)?,
                target_instance_type: row.get(4)?,
                target_package_path: row.get(5)?,
            })
        })?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(DbError::from)
    }

    pub fn find_translation_dependencies(
        &self,
        source_instance: u64,
    ) -> Result<Vec<ResolvedTranslationDependency>> {
        let mut stmt = self.conn.prepare(TRANSLATION_DEPENDENCIES_QUERY)?;

        let rows = stmt.query_map(params![source_instance], |row| {
            Ok(ResolvedTranslationDependency {
                source_instance: row.get(0)?,
                stbl_key_hash: row.get(1)?,
                translated_text: row.get(2)?,
                stbl_package_path: row.get(3)?,
            })
        })?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(DbError::from)
    }

    pub fn get_instance_types(&self) -> Result<Vec<InstanceTypeEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT instance_type_id, name FROM instance_types WHERE name <> '' ORDER BY LOWER(name) ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(InstanceTypeEntry {
                instance_type_id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(DbError::from)
    }

    pub fn get_addons(&self) -> Result<Vec<AddonEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT addon_id, code, name FROM addons WHERE UPPER(code) <> 'DELTA' ORDER BY CASE WHEN UPPER(code) = 'DATA' THEN 0 ELSE 1 END ASC, code ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let addon_id: u32 = row.get(0)?;
            let code: String = row.get(1)?;
            let stored_name: String = row.get(2)?;
            let mapped = addon_display_name(&code);
            let name = if mapped == code { stored_name } else { mapped };
            Ok(AddonEntry {
                addon_id,
                code,
                name,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(DbError::from)
    }

    pub fn search_tuning_resources(&self, filter: &TuningSearchFilter) -> Result<Vec<XmlNameEntry>> {
        if let Some(ref ids) = filter.instance_type_ids
            && ids.is_empty()
        {
            return Ok(Vec::new());
        }
        if let Some(ref ids) = filter.addon_ids
            && ids.is_empty()
        {
            return Ok(Vec::new());
        }

        let terms: Vec<String> = filter
            .query
            .split_whitespace()
            .map(|t| t.to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();

        let mut conditions = Vec::new();
        let mut sql_params: Vec<String> = Vec::with_capacity(terms.len());

        for term in &terms {
            let idx = sql_params.len() + 1;
            conditions.push(format!("contains(LOWER(x.name), ?{idx})"));
            sql_params.push(term.clone());
        }

        if let Some(ref type_ids) = filter.instance_type_ids {
            let list = type_ids
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            conditions.push(format!("x.instance_type_id IN ({list})"));
        }

        if let Some(ref addon_ids) = filter.addon_ids {
            let mut expanded_ids = addon_ids.clone();
            // Include legacy `DELTA` addon rows whenever `Data` (Base Game) is selected.
            if let Ok(Some((Some(data_id), Some(delta_id)))) = self
                .conn
                .query_row(
                    "SELECT
                        (SELECT addon_id FROM addons WHERE UPPER(code) = 'DATA' LIMIT 1),
                        (SELECT addon_id FROM addons WHERE UPPER(code) = 'DELTA' LIMIT 1)",
                    [],
                    |row| Ok((row.get::<_, Option<u32>>(0)?, row.get::<_, Option<u32>>(1)?)),
                )
                .optional()
                && expanded_ids.contains(&data_id)
                && !expanded_ids.contains(&delta_id)
            {
                expanded_ids.push(delta_id);
            }

            let list = expanded_ids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            conditions.push(format!("p.addon_id IN ({list})"));
        }

        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };

        let limit_clause = if filter.limit > 0 {
            format!("LIMIT {}", filter.limit)
        } else {
            String::new()
        };

        let sql = format!(
            "SELECT
                x.instance,
                x.name,
                COALESCE(c.name, ''),
                COALESCE(it.name, ''),
                COALESCE(p.relative_path, '')
            FROM xml_names x
            LEFT JOIN class_names c ON x.class_name_id = c.class_name_id
            LEFT JOIN instance_types it ON x.instance_type_id = it.instance_type_id
            LEFT JOIN packages p ON x.package_id = p.package_id
            {where_clause}
            ORDER BY LOWER(x.name) ASC, x.instance ASC
            {limit_clause}"
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(sql_params.iter()), |row| {
            Ok(XmlNameEntry {
                instance: row.get(0)?,
                name: row.get(1)?,
                class_name: row.get(2)?,
                instance_type: row.get(3)?,
                relative_package_path: row.get(4)?,
            })
        })?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(DbError::from)
    }

    fn get_count(&self, query: &str) -> Result<usize> {
        let count = self.conn.query_row(query, [], |row| row.get(0))?;
        Ok(count)
    }
}

impl StringLookup for ResourceDatabase {
    fn get_string(&self, key_hash: u32) -> Option<Cow<'_, str>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT text FROM string_table WHERE key_hash = ?")
            .ok()?;

        let mut rows = stmt.query(params![key_hash]).ok()?;
        let row = rows.next().ok()??;
        row.get::<_, String>(0).ok().map(Cow::Owned)
    }
}

impl XmlNameLookup for ResourceDatabase {
    fn get_xml_name_and_class(&self, instance: u64) -> Option<(Cow<'_, str>, Cow<'_, str>)> {
        let mut stmt = self.conn.prepare_cached(XML_NAME_AND_CLASS_QUERY).ok()?;
        let mut rows = stmt.query(params![instance]).ok()?;
        let row = rows.next().ok()??;
        Some((
            Cow::Owned(row.get::<_, String>(0).ok()?),
            Cow::Owned(row.get::<_, String>(1).ok()?),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_outgoing_and_incoming_dependencies() {
        let mut db = ResourceDatabase::open_in_memory().unwrap();
        let mut batch = ExtractionBatch::for_package("BaseGame/SimulationFullBuild0.package");
        batch
            .add_xml_name_bytes(b"loot_A", b"100", Some(b"LootActions"), Some(b"action"))
            .unwrap();
        batch
            .add_xml_name_bytes(b"buff_B", b"200", Some(b"Buff"), Some(b"buff"))
            .unwrap();
        batch.add_resource_dependency(100, 200);
        batch.add_stbl_string(0xABCD_1234, "Hello World");
        batch.add_translation_dependency(100, 0xABCD_1234);
        db.flush_batch(&batch).unwrap();

        let bundle_100 = db.get_all_dependencies_by_id(100, true).unwrap();
        assert_eq!(bundle_100.outgoing_resources.len(), 1);
        assert_eq!(bundle_100.outgoing_resources[0].target_instance, 200);
        assert_eq!(
            bundle_100.outgoing_resources[0].target_name.as_deref(),
            Some("buff_B")
        );
        assert!(bundle_100.incoming_resources.is_empty());
        assert_eq!(bundle_100.translations.len(), 1);

        let bundle_200 = db.get_all_dependencies_by_id(200, true).unwrap();
        assert!(bundle_200.outgoing_resources.is_empty());
        assert_eq!(bundle_200.incoming_resources.len(), 1);
        assert_eq!(bundle_200.incoming_resources[0].source_instance, 100);
        assert_eq!(bundle_200.incoming_resources[0].target_instance, 200);
        assert_eq!(
            bundle_200.incoming_resources[0].target_name.as_deref(),
            Some("loot_A")
        );
    }

    #[test]
    fn test_game_version_setting_roundtrip() {
        let db = ResourceDatabase::open_in_memory().unwrap();
        assert_eq!(db.get_game_version().unwrap(), None);

        db.set_game_version("1.112.481.1030").unwrap();
        assert_eq!(
            db.get_game_version().unwrap().as_deref(),
            Some("1.112.481.1030")
        );

        db.set_game_version("1.113.277.1030").unwrap();
        assert_eq!(
            db.get_game_version().unwrap().as_deref(),
            Some("1.113.277.1030")
        );
    }

    #[test]
    fn test_addons_instance_types_and_multi_word_search() {
        let mut db = ResourceDatabase::open_in_memory().unwrap();
        let mut batch1 = ExtractionBatch::for_package("Data/Simulation/SimulationFullBuild0.package");
        batch1
            .add_xml_name_bytes(b"loot_Buff_IceCream_Sweet", b"101", Some(b"LootActions"), Some(b"action"))
            .unwrap();
        batch1
            .add_xml_name_bytes(b"buff_Happy_Base", b"102", Some(b"Buff"), Some(b"buff"))
            .unwrap();

        let mut batch2 = ExtractionBatch::for_package("EP01/SimulationFullBuild0.package");
        batch2
            .add_xml_name_bytes(b"trait_Alien_IceCream_Fan", b"201", Some(b"Trait"), Some(b"trait"))
            .unwrap();

        let mut batch3 = ExtractionBatch::for_package("Delta/SimulationDeltaBuild0.package");
        batch3
            .add_xml_name_bytes(b"buff_Delta_Base", b"301", Some(b"Buff"), Some(b"buff"))
            .unwrap();

        db.flush_batches(&[batch1, batch2, batch3]).unwrap();

        let addons = db.get_addons().unwrap();
        assert_eq!(addons.len(), 2);
        assert_eq!(addons[0].code, "Data");
        assert_eq!(addons[0].name, "Base Game");
        assert_eq!(addons[1].code, "EP01");
        assert_eq!(addons[1].name, "Get to Work");

        let types = db.get_instance_types().unwrap();
        let type_names: Vec<&str> = types.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(type_names, vec!["action", "buff", "trait"]);

        // Multi-word AND search across name
        let hits = db
            .search_tuning_resources(&TuningSearchFilter {
                query: "icecream fan".to_string(),
                instance_type_ids: None,
                addon_ids: None,
                limit: 100,
            })
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].instance, 201);

        // Filter by Data addon only
        let data_only = db
            .search_tuning_resources(&TuningSearchFilter {
                query: "icecream".to_string(),
                instance_type_ids: None,
                addon_ids: Some(vec![addons[0].addon_id]),
                limit: 100,
            })
            .unwrap();
        assert_eq!(data_only.len(), 1);
        assert_eq!(data_only[0].instance, 101);

        // Empty filter selection returns empty results
        let empty = db
            .search_tuning_resources(&TuningSearchFilter {
                query: "".to_string(),
                instance_type_ids: Some(Vec::new()),
                addon_ids: None,
                limit: 100,
            })
            .unwrap();
        assert!(empty.is_empty());
    }
}
