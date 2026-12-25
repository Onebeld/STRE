use crate::database::{DatabaseStats, ExtractionBatch, ResourceDatabase};
use crate::dbpf::converter::{
    JazzProcessor, TgiKey, extract_single_tuning_xml_with_type_bytes, index_combined_tuning_bytes,
};
use crate::dbpf::package::Package;
use crate::dbpf::resource::Resource;
pub use crate::dbpf::resource::{COMBINED_TUNING_TYPE, JAZZ_RESOURCE_TYPE};
use crate::dbpf::xml_writer::{AttributeNormalization, CombinedXmlProcessor};
use crate::errors::database::Result;
use crate::utils::make_relative_package_path;
use log::{debug, info, warn};
use rayon::iter::ParallelIterator;
use rayon::prelude::IntoParallelRefIterator;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// Target simulation package file names.
pub const SIM_FULL_BUILD_FILENAME: &str = "SimulationFullBuild0.package";
pub const SIM_DELTA_BUILD_FILENAME: &str = "SimulationDeltaBuild0.package";

/// Number of `JAZZ` resources per parallel work unit to balance Rayon thread pool load.
const JAZZ_CHUNK_SIZE: usize = 64;

#[must_use]
pub fn normalize_language_name(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_end_matches(".package");
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(rest) = trimmed
        .strip_prefix("Strings_")
        .or_else(|| trimmed.strip_prefix("strings_"))
        .or_else(|| {
            if trimmed.len() >= 8 && trimmed.is_char_boundary(8) && trimmed[..8].eq_ignore_ascii_case("Strings_") {
                Some(&trimmed[8..])
            } else {
                None
            }
        })
    {
        format!("Strings_{rest}")
    } else {
        format!("Strings_{trimmed}")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilteredGamePackages {
    pub full_build_packages: Vec<PathBuf>,
    pub delta_build_packages: Vec<PathBuf>,
    pub string_packages: Vec<PathBuf>,
    pub selected_language: Option<String>,
    pub available_languages: Vec<String>,
    pub total_selected_bytes: u64,
}

impl FilteredGamePackages {
    #[must_use]
    pub fn total_packages_count(&self) -> usize {
        self.full_build_packages.len()
            + self.delta_build_packages.len()
            + self.string_packages.len()
    }
}

/// Walks the game folder and selects **only** the target packages:
/// - `SimulationFullBuild0.package`
/// - `SimulationDeltaBuild0.package`
/// - `<SelectedLanguage>.package` (chosen from discovered `Strings_*.package` files).
pub fn discover_target_game_packages(
    root_dir: &Path,
    preferred_language: Option<&str>,
) -> std::io::Result<FilteredGamePackages> {
    let mut full_build_packages = Vec::new();
    let mut delta_build_packages = Vec::new();
    let mut strings_by_lang: HashMap<String, Vec<(PathBuf, u64)>> = HashMap::new();
    let mut full_and_delta_bytes = 0u64;

    let mut stack = vec![root_dir.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(err) => {
                debug!("Skipping directory {}: {}", dir.display(), err);
                continue;
            }
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };

            if file_type.is_dir() {
                stack.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };

            if file_name.eq_ignore_ascii_case(SIM_FULL_BUILD_FILENAME) {
                if let Ok(meta) = entry.metadata() {
                    full_and_delta_bytes += meta.len();
                }
                full_build_packages.push(path);
            } else if file_name.eq_ignore_ascii_case(SIM_DELTA_BUILD_FILENAME) {
                if let Ok(meta) = entry.metadata() {
                    full_and_delta_bytes += meta.len();
                }
                delta_build_packages.push(path);
            } else if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("package"))
                && stem.len() > 8
                && stem.is_char_boundary(8)
                && stem[..8].eq_ignore_ascii_case("Strings_")
            {
                let lang_code = &stem[8..];
                let canonical_lang = format!("Strings_{}", lang_code.to_ascii_uppercase());
                let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
                strings_by_lang
                    .entry(canonical_lang)
                    .or_default()
                    .push((path, len));
            }
        }
    }

    full_build_packages.sort();
    delta_build_packages.sort();

    let mut available_languages: Vec<String> = strings_by_lang.keys().cloned().collect();
    available_languages.sort();

    let selected_language = match preferred_language.map(normalize_language_name) {
        Some(pref) => available_languages
            .iter()
            .find(|l| l.eq_ignore_ascii_case(&pref))
            .cloned()
            .or_else(|| available_languages.first().cloned()),
        None => available_languages.first().cloned(),
    };

    let mut string_packages = Vec::new();
    let mut string_bytes = 0u64;
    if let Some(ref lang) = selected_language
        && let Some(list) = strings_by_lang.remove(lang)
    {
        for (p, sz) in list {
            string_bytes += sz;
            string_packages.push(p);
        }
    }
    string_packages.sort();

    Ok(FilteredGamePackages {
        full_build_packages,
        delta_build_packages,
        string_packages,
        selected_language,
        available_languages,
        total_selected_bytes: full_and_delta_bytes + string_bytes,
    })
}

/// Result of a fast index scan of a single simulation package (`FullBuild` or `DeltaBuild`).
struct ScannedSimIndex {
    package_path: PathBuf,
    tuning_res: Option<Resource>,
    pack_group: u32,
    jazz_resources: Vec<Resource>,
}

fn scan_sim_package_index(pkg_path: &Path, include_jazz: bool) -> Option<ScannedSimIndex> {
    let pkg = match Package::open(pkg_path) {
        Ok(p) => p,
        Err(e) => {
            warn!(
                "Failed to read package index '{}': {}",
                pkg_path.display(),
                e
            );
            return None;
        }
    };

    let tuning_res = pkg
        .resources()
        .iter()
        .find(|r| !r.is_deleted() && r.resource_type == COMBINED_TUNING_TYPE)
        .copied();

    let pack_group = tuning_res.as_ref().map_or(0, |r| r.group);

    let jazz_resources: Vec<Resource> = if include_jazz {
        pkg.resources()
            .iter()
            .filter(|r| !r.is_deleted() && r.resource_type == JAZZ_RESOURCE_TYPE)
            .copied()
            .collect()
    } else {
        Vec::new()
    };

    Some(ScannedSimIndex {
        package_path: pkg_path.to_path_buf(),
        tuning_res,
        pack_group,
        jazz_resources,
    })
}

/// Independent unit of parallel work for the Rayon thread pool.
enum ParallelWorkUnit {
    CombinedTuning {
        package_path: PathBuf,
        resource: Resource,
    },
    JazzChunk {
        package_path: PathBuf,
        resources: Vec<(u32, Resource)>,
    },
    StblPackage {
        package_path: PathBuf,
    },
}

impl ParallelWorkUnit {
    fn estimated_weight(&self) -> u64 {
        match self {
            Self::CombinedTuning { resource, .. } => u64::from(resource.decompressed_size) * 4,
            Self::JazzChunk { resources, .. } => resources
                .iter()
                .map(|(_, r)| u64::from(r.decompressed_size))
                .sum(),
            Self::StblPackage { .. } => 512 * 1024,
        }
    }
}

struct ExecutionPlan {
    work_units: Vec<ParallelWorkUnit>,
    active_tuning_groups_count: usize,
}

fn build_execution_plan(filtered: &FilteredGamePackages, include_jazz: bool) -> ExecutionPlan {
    let scanned_full: Vec<ScannedSimIndex> = filtered
        .full_build_packages
        .par_iter()
        .filter_map(|p| scan_sim_package_index(p, include_jazz))
        .collect();

    let scanned_delta: Vec<ScannedSimIndex> = filtered
        .delta_build_packages
        .par_iter()
        .filter_map(|p| scan_sim_package_index(p, include_jazz))
        .collect();

    let mut tuning_by_group: HashMap<u32, (PathBuf, Resource)> = HashMap::new();
    let mut jazz_by_tgi: HashMap<(u32, u32, u64), (PathBuf, Resource)> = HashMap::new();

    for scan in scanned_full.into_iter().chain(scanned_delta) {
        if let Some(res) = scan.tuning_res {
            tuning_by_group.insert(res.group, (scan.package_path.clone(), res));
        }
        if include_jazz {
            for jazz_res in scan.jazz_resources {
                let key = (jazz_res.resource_type, scan.pack_group, jazz_res.instance);
                jazz_by_tgi.insert(key, (scan.package_path.clone(), jazz_res));
            }
        }
    }

    let active_tuning_groups_count = tuning_by_group.len();

    let mut work_units: Vec<ParallelWorkUnit> = Vec::new();

    for (package_path, resource) in tuning_by_group.into_values() {
        work_units.push(ParallelWorkUnit::CombinedTuning {
            package_path,
            resource,
        });
    }

    if include_jazz {
        let mut jazz_by_pkg: HashMap<PathBuf, Vec<(u32, Resource)>> = HashMap::new();
        for ((_, pack_group, _), (pkg_path, res)) in jazz_by_tgi {
            jazz_by_pkg
                .entry(pkg_path)
                .or_default()
                .push((pack_group, res));
        }

        for (package_path, mut list) in jazz_by_pkg {
            list.sort_by_key(|(_, r)| r.position);
            for chunk in list.chunks(JAZZ_CHUNK_SIZE) {
                work_units.push(ParallelWorkUnit::JazzChunk {
                    package_path: package_path.clone(),
                    resources: chunk.to_vec(),
                });
            }
        }
    }

    for stbl_path in &filtered.string_packages {
        work_units.push(ParallelWorkUnit::StblPackage {
            package_path: stbl_path.clone(),
        });
    }

    work_units.sort_by_cached_key(|u| Reverse(u.estimated_weight()));

    ExecutionPlan {
        work_units,
        active_tuning_groups_count,
    }
}

fn execute_work_unit(unit: &ParallelWorkUnit, base_path: &Path) -> (ExtractionBatch, usize) {
    match unit {
        ParallelWorkUnit::CombinedTuning {
            package_path,
            resource,
        } => {
            let rel_path = make_relative_package_path(package_path, Some(base_path));
            let mut batch = ExtractionBatch::for_package(rel_path);

            let file = match File::open(package_path) {
                Ok(f) => f,
                Err(e) => {
                    warn!(
                        "Failed to open CombinedTuning package '{}': {}",
                        package_path.display(),
                        e
                    );
                    return (batch, 0);
                }
            };
            let mut file = BufReader::with_capacity(64 * 1024, file);
            let raw_bytes = match resource.read_data(&mut file, true) {
                Ok(b) => b,
                Err(e) => {
                    warn!(
                        "Failed to decompress CombinedTuning in package '{}': {}",
                        package_path.display(),
                        e
                    );
                    return (batch, 0);
                }
            };

            if raw_bytes.starts_with(b"DATA") {
                if let Err(e) = index_combined_tuning_bytes(&raw_bytes, &mut batch) {
                    warn!(
                        "Error parsing binary CombinedTuning in '{}': {}",
                        package_path.display(),
                        e
                    );
                }
            } else {
                let xml_proc =
                    CombinedXmlProcessor::new(resource.group, AttributeNormalization::None);
                if let Err(e) = xml_proc.index_combined_xml(Cursor::new(raw_bytes), &mut batch) {
                    warn!(
                        "Error parsing text CombinedTuning in '{}': {}",
                        package_path.display(),
                        e
                    );
                }
            }

            (batch, 0)
        }
        ParallelWorkUnit::JazzChunk {
            package_path,
            resources,
        } => {
            let rel_path = make_relative_package_path(package_path, Some(base_path));
            let mut batch = ExtractionBatch::for_package(rel_path);

            let Ok(file) = File::open(package_path) else {
                warn!("Failed to open JAZZ package '{}'", package_path.display());
                return (batch, 0);
            };
            let mut file = BufReader::with_capacity(64 * 1024, file);

            for &(pack_group, ref jazz_res) in resources {
                if let Ok(raw_bytes) = jazz_res.read_data(&mut file, true) {
                    let processor = JazzProcessor::new(TgiKey {
                        resource_type: jazz_res.resource_type,
                        group: pack_group,
                        instance: jazz_res.instance,
                    });
                    if let Err(e) = processor.index_bytes(&raw_bytes, &mut batch) {
                        debug!(
                            "Skipping JAZZ resource 0x{:016X} in '{}': {}",
                            jazz_res.instance,
                            package_path.display(),
                            e
                        );
                    }
                }
            }

            (batch, 0)
        }
        ParallelWorkUnit::StblPackage { package_path } => {
            let rel_path = make_relative_package_path(package_path, Some(base_path));
            let mut batch = ExtractionBatch::for_package(rel_path);

            let mut pkg = match Package::open(package_path) {
                Ok(p) => p,
                Err(e) => {
                    warn!(
                        "Failed to open STBL package '{}': {}",
                        package_path.display(),
                        e
                    );
                    return (batch, 0);
                }
            };
            let entries_count = pkg.len();
            if let Err(e) = ResourceDatabase::extract_stbl_from_package(&mut pkg, &mut batch) {
                warn!(
                    "Error reading STBL from '{}': {}",
                    package_path.display(),
                    e
                );
            }
            (batch, entries_count)
        }
    }
}

/// Progress stages emitted by [`run_game_indexing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexingStage {
    DiscoveringPackages,
    BuildingPlan {
        packages_count: usize,
    },
    ExtractingResources {
        completed_units: usize,
        total_units: usize,
    },
    WritingDatabase {
        batches_count: usize,
    },
    Completed,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn run_game_indexing<F>(
    game_path: &Path,
    preferred_language: Option<&str>,
    include_jazz: bool,
    db: &mut ResourceDatabase,
    on_progress: F,
) -> Result<DatabaseStats>
where
    F: Fn(&IndexingStage) + Send + Sync,
{
    let total_start = Instant::now();
    info!(
        "Starting resource indexing: base_path='{}', language={:?}, include_jazz={}",
        game_path.display(),
        preferred_language,
        include_jazz
    );

    db.set_base_path(game_path)?;

    on_progress(&IndexingStage::DiscoveringPackages);
    let discovery_start = Instant::now();
    let filtered = discover_target_game_packages(game_path, preferred_language)?;
    on_progress(&IndexingStage::BuildingPlan {
        packages_count: filtered.total_packages_count(),
    });
    let plan = build_execution_plan(&filtered, include_jazz);
    let discovery_and_plan_time = discovery_start.elapsed();

    info!(
        "Stage 1 completed in {:?}: selected {} packages ({:.2} MiB), active tuning groups: {}, Rayon tasks: {}",
        discovery_and_plan_time,
        filtered.total_packages_count(),
        (filtered.total_selected_bytes as f64) / (1024.0 * 1024.0),
        plan.active_tuning_groups_count,
        plan.work_units.len()
    );

    let extract_start = Instant::now();
    let total_units = plan.work_units.len();
    let completed = AtomicUsize::new(0);
    on_progress(&IndexingStage::ExtractingResources {
        completed_units: 0,
        total_units,
    });

    let unit_results: Vec<(ExtractionBatch, usize)> = plan
        .work_units
        .par_iter()
        .map(|unit| {
            let result = execute_work_unit(unit, game_path);
            let completed_units = completed.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(&IndexingStage::ExtractingResources {
                completed_units,
                total_units,
            });
            result
        })
        .collect();

    let mut batches = Vec::with_capacity(unit_results.len());
    for (batch, _entries) in unit_results {
        if batch.total_records() > 0 || !batch.packages.is_empty() {
            batches.push(batch);
        }
    }
    let parallel_extract_time = extract_start.elapsed();

    info!(
        "Stage 2 completed in {:?}: produced {} non-empty batches",
        parallel_extract_time,
        batches.len()
    );

    on_progress(&IndexingStage::WritingDatabase {
        batches_count: batches.len(),
    });
    let flush_start = Instant::now();
    db.flush_batches(&batches)?;
    let db_flush_time = flush_start.elapsed();

    info!(
        "Stage 3 completed in {:?}",
        db_flush_time
    );

    let db_stats = db.get_stats()?;
    on_progress(&IndexingStage::Completed);

    let total_time = total_start.elapsed();
    info!(
        "Indexing completed in {:?}: packages={}, resources={}, classes={}, types={}, STBL={}, resource_deps={}, translation_deps={}",
        total_time,
        db_stats.packages_count,
        db_stats.resources_count,
        db_stats.class_names_count,
        db_stats.instance_types_count,
        db_stats.stbl_strings_count,
        db_stats.resource_dependencies_count,
        db_stats.translation_dependencies_count
    );

    Ok(db_stats)
}

#[derive(Debug, Clone)]
pub struct ExtractedResourceXml {
    pub resource_type: u32,
    pub instance: u64,
    pub name: String,
    pub xml_bytes: Vec<u8>,
}

/// Extracts a single tuning or JAZZ resource from its source `.package` and resolves reference comments.
pub fn extract_resource_xml(
    db: &ResourceDatabase,
    instance: u64,
    attr_norm: AttributeNormalization,
) -> Result<Option<ExtractedResourceXml>> {
    let Some(entry) = db.get_xml_entry_by_instance(instance)? else {
        return Ok(None);
    };

    let pkg_path = db.resolve_relative_package_path(&entry.relative_package_path)?;
    let mut pkg = Package::open(&pkg_path)?;

    if entry.class_name == "JAZZ" || entry.instance_type == "ASM" {
        let Some(res) = pkg
            .resources()
            .iter()
            .find(|r| !r.is_deleted() && r.resource_type == JAZZ_RESOURCE_TYPE && r.instance == instance)
            .copied()
        else {
            return Ok(None);
        };

        let xml_bytes = {
            let raw = pkg.get_resource_data(&res)?;
            JazzProcessor::new(TgiKey {
                resource_type: res.resource_type,
                group: res.group,
                instance: res.instance,
            })
            .render_xml_bytes(Cursor::new(raw))?
        };

        return Ok(Some(ExtractedResourceXml {
            resource_type: JAZZ_RESOURCE_TYPE,
            instance,
            name: entry.name,
            xml_bytes,
        }));
    }

    let Some(combined_res) = pkg
        .resources()
        .iter()
        .find(|r| !r.is_deleted() && r.resource_type == COMBINED_TUNING_TYPE)
        .copied()
    else {
        return Ok(None);
    };

    let mut file = BufReader::with_capacity(64 * 1024, File::open(&pkg_path)?);
    let raw_bytes = combined_res.read_data(&mut file, true)?;

    let extracted = if raw_bytes.starts_with(b"DATA") {
        extract_single_tuning_xml_with_type_bytes(
            &raw_bytes,
            instance,
            attr_norm,
            Some(db),
            Some(db),
        )?
    } else {
        let xml_proc = CombinedXmlProcessor::new(combined_res.group, attr_norm);
        if let Some(mut doc) = xml_proc.extract_tuning_by_instance(Cursor::new(raw_bytes), instance)?
        {
            let mut xml_bytes = Vec::with_capacity(4096);
            xml_bytes.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
            xml_proc.render_tuning_doc(&mut doc, &mut xml_bytes, Some(db), Some(db))?;
            Some((doc.resource_type, xml_bytes))
        } else {
            None
        }
    };

    Ok(extracted.map(|(resource_type, xml_bytes)| ExtractedResourceXml {
        resource_type,
        instance,
        name: entry.name,
        xml_bytes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_language_name_ascii_and_unicode() {
        assert_eq!(normalize_language_name("ENG_US"), "Strings_ENG_US");
        assert_eq!(
            normalize_language_name("strings_rus_ru.package"),
            "Strings_rus_ru"
        );
        // Must not panic when multi-byte UTF-8 characters cross byte index 8
        assert_eq!(normalize_language_name("Français_FR"), "Strings_Français_FR");
        assert_eq!(normalize_language_name(""), "");
    }

    #[test]
    fn test_run_game_indexing_emits_stages_on_empty_dir() {
        let temp_dir = std::env::temp_dir().join("stre_test_empty_game_dir");
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        let mut db = ResourceDatabase::open_in_memory().unwrap();
        let stages = std::sync::Mutex::new(Vec::new());

        let stats = run_game_indexing(&temp_dir, None, true, &mut db, |stage| {
            stages.lock().unwrap().push(*stage);
        })
        .unwrap();

        let _ = fs::remove_dir_all(&temp_dir);

        assert_eq!(stats, DatabaseStats::default());
        assert_eq!(db.get_base_path().unwrap(), Some(temp_dir));

        let recorded = stages.into_inner().unwrap();
        assert_eq!(
            recorded,
            vec![
                IndexingStage::DiscoveringPackages,
                IndexingStage::BuildingPlan { packages_count: 0 },
                IndexingStage::ExtractingResources {
                    completed_units: 0,
                    total_units: 0,
                },
                IndexingStage::WritingDatabase { batches_count: 0 },
                IndexingStage::Completed,
            ]
        );
    }
}
