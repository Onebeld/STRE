use crate::database::{ExtractionBatch, StringLookup, XmlNameLookup, parse_u64_ascii};
pub use crate::dbpf::resource::MODULE_TUNING_TYPE;
use crate::errors::xml::{Result, XmlProcessError};
use crate::utils::{FxBuildHasher, FxHashMap, collapse_double_dashes};
use quick_xml::events::{BytesComment, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::rc::Rc;

pub const N_FLAG_NONE: u8 = 0;
pub const N_FLAG_NORMAL: u8 = 1;
pub const N_FLAG_LEAF_NO_XREF: u8 = 2;
pub const N_FLAG_GROUP_NO_XREF: u8 = 3;

const MAX_XML_RECURSION_DEPTH: usize = 256;

#[inline]
#[must_use]
pub fn is_no_xref_bytes(n_bytes: &[u8]) -> bool {
    matches!(
        n_bytes,
        b"jig"
            | b"cost"
            | b"model"
            | b"plant"
            | b"amount"
            | b"weight"
            | b"CASPart"
            | b"cas_part"
            | b"treasure"
            | b"add_weight"
            | b"base_value"
            | b"definition"
            | b"jig_to_use"
            | b"multiplier"
            | b"DefaultPart"
            | b"lower_bound"
            | b"upper_bound"
            | b"MatchingPart"
            | b"max_duration"
            | b"MannequinPart"
            | b"actual_object"
            | b"default_value"
            | b"time_overhead"
            | b"Spawn Point ID"
            | b"bassinet_to_use"
            | b"destination_lot"
            | b"WorldDescription"
            | b" _household_funds"
            | b"_household_funds"
            | b"collectable_item"
            | b"max_value_tuning"
            | b"object_reference"
            | b"House Description"
            | b"RegionDescription"
            | b"object_definition"
            | b"Region Description"
            | b"decoration_resource"
            | b"fallback_definition"
            | b"magazine_collection"
            | b"wall_mounted_object"
            | b"object_to_be_mailed"
            | b"Street Description ID"
            | b"LARGE_PORTRAIT_OBJ_DEF"
            | b"TEMPLE_LOT_DESCRIPTION"
            | b"MEDIUM_PORTRAIT_OBJ_DEF"
            | b"SMALL_LANDSCAPE_OBJ_DEF"
            | b"default_object_to_create"
            | b"CHEF_STATION_PAN_OBJECT"
            | b"CHEF_STATION_POT_OBJECT"
            | b"maximum_auto_satisfy_time"
            | b"Template House Description"
            | b"_default_convergence_value"
            | b"attractor point definition"
            | b"pet_crate_object_definition"
            | b"restaurant_menu_icon_definition"
            | b"CHEF_STATION_CUTTING_BOARD_OBJECT"
            | b"CHEF_STATION_SERVING_PLATTER_OBJECT"
            | b"sign_definition"
    )
}

#[inline]
#[must_use]
pub fn is_group_no_xref_bytes(n_bytes: &[u8]) -> bool {
    matches!(
        n_bytes,
        b"ResourceIds"
            | b"ingredients"
            | b"resource_key"
            | b"possible_fish"
            | b"ingredient_list"
            | b"ObjectDefinitions"
            | b"BABY_BASSINET_DEFINITION_MAP"
    )
}

#[inline]
#[must_use]
pub fn is_no_xref_name(name: &str) -> bool {
    is_no_xref_bytes(name.as_bytes())
}

#[inline]
#[must_use]
pub fn is_group_no_xref_name(name: &str) -> bool {
    is_group_no_xref_bytes(name.as_bytes())
}

#[inline]
#[must_use]
pub fn classify_n_bytes(n_bytes: &[u8]) -> u8 {
    if is_group_no_xref_bytes(n_bytes) {
        N_FLAG_GROUP_NO_XREF
    } else if is_no_xref_bytes(n_bytes) {
        N_FLAG_LEAF_NO_XREF
    } else {
        N_FLAG_NORMAL
    }
}

#[must_use]
pub fn get_tuning_type_id(type_name: &str) -> u32 {
    let effective = if type_name == "relbit" {
        "relationshipbit"
    } else {
        type_name
    };
    fnv1_32(effective)
}

#[must_use]
pub const fn fnv1_32(s: &str) -> u32 {
    let bytes = s.as_bytes();
    let mut hash: u32 = 0x811C_9DC5;
    let mut i = 0;
    while i < bytes.len() {
        hash = hash.wrapping_mul(0x0100_0193);
        hash ^= bytes[i] as u32;
        i += 1;
    }
    hash
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeNormalization {
    #[default]
    #[serde(alias = "")]
    None,
    #[serde(alias = "nt")]
    NameThenType,
    #[serde(alias = "tn")]
    TypeThenName,
}

impl AttributeNormalization {
    #[must_use]
    pub fn from_opt_str(s: Option<&str>) -> Self {
        match s.unwrap_or("none").trim().to_ascii_lowercase().as_str() {
            "nt" | "name_then_type" => Self::NameThenType,
            "tn" | "type_then_name" => Self::TypeThenName,
            _ => Self::None,
        }
    }

    /// Reorders `n` and `t` attributes in-place when both are present.
    #[inline]
    pub fn apply<K: AsRef<[u8]>, V>(self, attrs: &mut Vec<(K, V)>) {
        if self == Self::None {
            return;
        }
        let has_n = attrs.iter().any(|(k, _)| k.as_ref() == b"n");
        let has_t = attrs.iter().any(|(k, _)| k.as_ref() == b"t");
        if !has_n || !has_t {
            return;
        }
        let target_key: &[u8] = match self {
            Self::NameThenType => b"t",
            Self::TypeThenName => b"n",
            Self::None => return,
        };
        if let Some(pos) = attrs.iter().position(|(k, _)| k.as_ref() == target_key) {
            let pair = attrs.remove(pos);
            attrs.push(pair);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlNode {
    Element(XmlElement),
    Text(String),
    Comment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlElement {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
}

impl XmlElement {
    #[must_use]
    pub fn get_attr(&self, key: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn set_or_append_attr(&mut self, key: String, value: String) {
        if let Some(slot) = self.attributes.iter_mut().find(|(k, _)| k == &key) {
            slot.1 = value;
        } else {
            self.attributes.push((key, value));
        }
    }

    pub fn remove_attr(&mut self, key: &str) -> Option<(String, String)> {
        let pos = self.attributes.iter().position(|(k, _)| k == key)?;
        Some(self.attributes.remove(pos))
    }

    #[must_use]
    pub fn inner_text(&self) -> Option<&str> {
        if self.children.len() == 1
            && let XmlNode::Text(t) = &self.children[0]
        {
            return Some(t.as_str());
        }
        None
    }

    #[must_use]
    pub fn has_element_children(&self) -> bool {
        self.children
            .iter()
            .any(|c| matches!(c, XmlNode::Element(_)))
    }
}

#[derive(Debug, Clone)]
pub struct ExtractedTuningDoc {
    pub resource_type: u32,
    pub group: u32,
    pub instance: u64,
    pub name: String,
    pub class_name: String,
    pub instance_type: String,
    pub folder_name: String,
    pub root: XmlElement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParsedLeafDep {
    Resource(u64),
    Translation(u32),
}

impl ParsedLeafDep {
    #[inline]
    pub fn emit_into_vecs(self, res_out: &mut Vec<u64>, trans_out: &mut Vec<u32>) {
        match self {
            Self::Resource(target) => res_out.push(target),
            Self::Translation(hash) => trans_out.push(hash),
        }
    }

    #[inline]
    pub fn emit_into_batch(self, source_instance: u64, batch: &mut ExtractionBatch) {
        match self {
            Self::Resource(target) => batch.add_resource_dependency(source_instance, target),
            Self::Translation(key_hash) => {
                batch.add_translation_dependency(source_instance, key_hash);
            }
        }
    }
}

#[inline]
#[must_use]
pub fn parse_leaf_dep_bytes(bytes: &[u8]) -> Option<ParsedLeafDep> {
    let slice = bytes.trim_ascii();
    let &first = slice.first()?;
    if !first.is_ascii_digit() {
        return None;
    }

    if slice.len() > 2 && first == b'0' && (slice[1] == b'x' || slice[1] == b'X') {
        let hex_digits = &slice[2..];
        if hex_digits.is_empty() || hex_digits.len() > 8 {
            return None;
        }
        let mut val: u32 = 0;
        for &b in hex_digits {
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return None,
            };
            val = (val << 4) | u32::from(digit);
        }
        Some(ParsedLeafDep::Translation(val))
    } else {
        let val = parse_u64_ascii(slice)?;
        (val != 0).then_some(ParsedLeafDep::Resource(val))
    }
}

/// Formats an XML comment string for a leaf dependency (`Translation` or `Resource`) using the provided lookup maps.
#[inline]
pub fn resolve_leaf_dep_comment<X, S>(
    dep: ParsedLeafDep,
    xml_lookup: Option<&X>,
    string_lookup: Option<&S>,
) -> Option<String>
where
    X: XmlNameLookup + ?Sized,
    S: StringLookup + ?Sized,
{
    match dep {
        ParsedLeafDep::Translation(key_hash) => {
            let stbl_text = string_lookup?.get_string(key_hash)?;
            let sanitized = collapse_double_dashes(&stbl_text);
            Some(format!("String: \"{sanitized}\""))
        }
        ParsedLeafDep::Resource(target_id) => {
            let (name, class_name) = xml_lookup?.get_xml_name_and_class(target_id)?;
            if class_name.is_empty() {
                Some(name.into_owned())
            } else {
                Some(format!("{class_name}: {name}"))
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SharedNodeSummary {
    pub template_n_flag: u8,
    pub has_element_children: bool,
    pub leaf_dep: Option<ParsedLeafDep>,
    pub child_resource_deps: Vec<u64>,
    pub child_translation_deps: Vec<u32>,
}

impl SharedNodeSummary {
    #[inline]
    const fn effective_flag(&self, override_n_flag: u8) -> u8 {
        if override_n_flag != N_FLAG_NONE {
            override_n_flag
        } else {
            self.template_n_flag
        }
    }

    #[inline]
    pub fn emit_into_vecs_with_flag(
        &self,
        override_n_flag: u8,
        res_out: &mut Vec<u64>,
        trans_out: &mut Vec<u32>,
    ) {
        let eff_flag = self.effective_flag(override_n_flag);
        if eff_flag == N_FLAG_GROUP_NO_XREF {
            return;
        }

        if self.has_element_children {
            res_out.extend_from_slice(&self.child_resource_deps);
            trans_out.extend_from_slice(&self.child_translation_deps);
        } else if eff_flag != N_FLAG_LEAF_NO_XREF
            && let Some(dep) = self.leaf_dep
        {
            dep.emit_into_vecs(res_out, trans_out);
        }
    }

    #[inline]
    pub fn emit_into_batch_with_flag(
        &self,
        override_n_flag: u8,
        source_instance: u64,
        batch: &mut ExtractionBatch,
    ) {
        let eff_flag = self.effective_flag(override_n_flag);
        if eff_flag == N_FLAG_GROUP_NO_XREF {
            return;
        }

        if self.has_element_children {
            batch.add_resource_dependencies_slice(source_instance, &self.child_resource_deps);
            batch
                .add_translation_dependencies_slice(source_instance, &self.child_translation_deps);
        } else if eff_flag != N_FLAG_LEAF_NO_XREF
            && let Some(dep) = self.leaf_dep
        {
            dep.emit_into_batch(source_instance, batch);
        }
    }
}

#[derive(Debug, Clone, Default)]
struct FlatGNode {
    is_r_tag: bool,
    x_key: Option<u32>,
    n_flag: u8,
    leaf_dep: Option<ParsedLeafDep>,
    children: Vec<u32>,
}

struct StreamElementFrame {
    is_r_tag: bool,
    x_id: Option<u32>,
    n_flag: u8,
    skip_subtree: bool,
    ignore_leaf: bool,
    has_child_elements: bool,
    leaf_dep: Option<ParsedLeafDep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IndexSectionState {
    Root,
    InG,
    InRFolder,
    InTuning(u64),
}

pub struct CombinedXmlProcessor {
    pub output_group: u32,
    pub attr_normalization: AttributeNormalization,
}

impl CombinedXmlProcessor {
    #[must_use]
    pub const fn new(output_group: u32, attr_normalization: AttributeNormalization) -> Self {
        Self {
            output_group,
            attr_normalization,
        }
    }

    /// Streams through a combined XML document (`<c>`), building a flat arena for `<g>`
    /// and indexing `<I>` / `<M>` nodes under `<R>` on the fly without constructing a DOM tree.
    pub fn index_combined_xml<R: BufRead>(
        &self,
        reader: R,
        batch: &mut ExtractionBatch,
    ) -> Result<usize> {
        let mut xml_reader = Reader::from_reader(reader);
        xml_reader.config_mut().trim_text(false);

        let mut buf = Vec::with_capacity(4096);
        let mut state = IndexSectionState::Root;

        let mut g_arena: Vec<FlatGNode> = Vec::new();
        let mut g_x_to_node: FxHashMap<u32, u32> = FxHashMap::default();
        let mut g_stack: Vec<u32> = Vec::new();
        let mut shared_summaries: FxHashMap<u32, SharedNodeSummary> = FxHashMap::default();

        let mut tuning_stack: Vec<StreamElementFrame> = Vec::with_capacity(32);
        let mut indexed_count = 0usize;

        loop {
            match xml_reader.read_event_into(&mut buf)? {
                Event::Start(e) => {
                    let name_bytes = e.name();
                    let tag_raw = name_bytes.as_ref();

                    match state {
                        IndexSectionState::InG => {
                            push_g_node(
                                &e,
                                tag_raw == "r",
                                true,
                                &mut g_arena,
                                &mut g_x_to_node,
                                &mut g_stack,
                            )?;
                        }
                        IndexSectionState::InTuning(_) => {
                            if let Some(parent) = tuning_stack.last_mut() {
                                parent.has_child_elements = true;
                            }
                            let parent_skip =
                                tuning_stack.last().is_some_and(|p| p.skip_subtree);
                            let frame =
                                build_stream_frame_fast(&e, tag_raw == "r", parent_skip)?;
                            tuning_stack.push(frame);
                        }
                        IndexSectionState::InRFolder if tag_raw == "I" || tag_raw == "M" => {
                            if let Some((instance_id, root_n_flag)) =
                                register_tuning_header_fast(&e, batch)?
                            {
                                let skip_root = root_n_flag == N_FLAG_GROUP_NO_XREF;
                                state = IndexSectionState::InTuning(instance_id);
                                tuning_stack.clear();
                                tuning_stack.push(StreamElementFrame {
                                    is_r_tag: false,
                                    x_id: None,
                                    n_flag: root_n_flag,
                                    skip_subtree: skip_root,
                                    ignore_leaf: false,
                                    has_child_elements: false,
                                    leaf_dep: None,
                                });
                                indexed_count += 1;
                            }
                        }
                        IndexSectionState::Root | IndexSectionState::InRFolder => {
                            if tag_raw == "g" {
                                state = IndexSectionState::InG;
                                g_arena.clear();
                                g_x_to_node.clear();
                                g_stack.clear();
                                g_arena.push(FlatGNode::default());
                                g_stack.push(0);
                            } else if tag_raw == "R" {
                                state = IndexSectionState::InRFolder;
                            }
                        }
                    }
                }
                Event::Empty(e) => {
                    let name_bytes = e.name();
                    let tag_raw = name_bytes.as_ref();

                    match state {
                        IndexSectionState::InG => {
                            push_g_node(
                                &e,
                                tag_raw == "r",
                                false,
                                &mut g_arena,
                                &mut g_x_to_node,
                                &mut g_stack,
                            )?;
                        }
                        IndexSectionState::InTuning(source_id) => {
                            if let Some(parent) = tuning_stack.last_mut() {
                                parent.has_child_elements = true;
                            }
                            let parent_skip =
                                tuning_stack.last().is_some_and(|p| p.skip_subtree);
                            if !parent_skip && tag_raw == "r" {
                                let (x_opt, n_flag) = extract_x_and_n_flag_fast(&e)?;
                                if let Some(x_id) = x_opt {
                                    let summary = shared_summaries.get(&x_id).ok_or_else(|| {
                                        XmlProcessError::MissingSharedNode(x_id.to_string())
                                    })?;
                                    summary.emit_into_batch_with_flag(n_flag, source_id, batch);
                                }
                            }
                        }
                        IndexSectionState::InRFolder
                            if (tag_raw == "I" || tag_raw == "M")
                                && register_tuning_header_fast(&e, batch)?.is_some() =>
                        {
                            indexed_count += 1;
                        }
                        _ => {}
                    }
                }
                Event::Text(t) => {
                    let raw_text = t.as_ref();
                    match state {
                        IndexSectionState::InG => {
                            if let Some(&top_idx) = g_stack.last() {
                                let node = &mut g_arena[top_idx as usize];
                                if node.children.is_empty() && node.leaf_dep.is_none() {
                                    node.leaf_dep = parse_leaf_dep_bytes(raw_text.as_bytes());
                                }
                            }
                        }
                        IndexSectionState::InTuning(_) => {
                            if let Some(top) = tuning_stack.last_mut()
                                && !top.skip_subtree
                                && !top.ignore_leaf
                                && !top.has_child_elements
                                && top.leaf_dep.is_none()
                            {
                                top.leaf_dep = parse_leaf_dep_bytes(raw_text.as_bytes());
                            }
                        }
                        _ => {}
                    }
                }
                Event::End(e) => {
                    let name_bytes = e.name();
                    let tag_raw = name_bytes.as_ref();

                    match state {
                        IndexSectionState::InG => {
                            let _ = g_stack.pop();
                            if g_stack.is_empty() {
                                state = IndexSectionState::Root;
                                shared_summaries =
                                    build_flat_shared_summaries(&g_arena, &g_x_to_node)?;
                                g_arena.clear();
                                g_x_to_node.clear();
                            }
                        }
                        IndexSectionState::InTuning(source_id) => {
                            if let Some(frame) = tuning_stack.pop()
                                && !frame.skip_subtree
                            {
                                if frame.is_r_tag {
                                    if let Some(x_id) = frame.x_id {
                                        let summary =
                                            shared_summaries.get(&x_id).ok_or_else(|| {
                                                XmlProcessError::MissingSharedNode(
                                                    x_id.to_string(),
                                                )
                                            })?;
                                        summary.emit_into_batch_with_flag(
                                            frame.n_flag,
                                            source_id,
                                            batch,
                                        );
                                    }
                                } else if !frame.has_child_elements
                                    && !frame.ignore_leaf
                                    && let Some(dep) = frame.leaf_dep
                                {
                                    dep.emit_into_batch(source_id, batch);
                                }
                            }
                            if tuning_stack.is_empty() {
                                state = IndexSectionState::InRFolder;
                            }
                        }
                        IndexSectionState::InRFolder if tag_raw == "R" => {
                            state = IndexSectionState::Root;
                        }
                        _ => {}
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buf.clear();
        }

        Ok(indexed_count)
    }

    /// Streams through a CombinedTuning XML document (`<c>`), indexing `<g>` shared nodes
    /// and materializing only the single `<I>` / `<M>` element whose `s == target_instance`.
    pub fn extract_tuning_by_instance<R: BufRead>(
        &self,
        reader: R,
        target_instance: u64,
    ) -> Result<Option<ExtractedTuningDoc>> {
        let mut xml_reader = Reader::from_reader(reader);
        xml_reader.config_mut().trim_text(false);

        let mut buf = Vec::with_capacity(4096);
        let mut shared_nodes: HashMap<String, Rc<XmlElement>> = HashMap::new();

        let mut in_g = false;
        let mut g_stack: Vec<XmlElement> = Vec::new();

        let mut current_folder_name = String::new();
        let mut current_folder_type = 0u32;
        let mut in_r_folder = false;

        let mut target_stack: Vec<XmlElement> = Vec::new();
        let mut target_res_type = 0u32;
        let mut skip_depth = 0usize;

        loop {
            match xml_reader.read_event_into(&mut buf)? {
                Event::Start(e) => {
                    if skip_depth > 0 {
                        skip_depth += 1;
                    } else if in_g {
                        g_stack.push(build_element_from_start(&e)?);
                    } else if !target_stack.is_empty() {
                        target_stack.push(build_element_from_start(&e)?);
                    } else if in_r_folder {
                        let name_bytes = e.name();
                        let tag = name_bytes.as_ref();
                        if tag == "I" || tag == "M" {
                            if element_matches_instance(&e, target_instance)? {
                                target_res_type = if tag == "I" {
                                    current_folder_type
                                } else {
                                    MODULE_TUNING_TYPE
                                };
                                target_stack.push(build_element_from_start(&e)?);
                            } else {
                                skip_depth = 1;
                            }
                        }
                    } else {
                        let name_bytes = e.name();
                        let tag = name_bytes.as_ref();
                        if tag == "g" {
                            in_g = true;
                        } else if tag == "R" {
                            in_r_folder = true;
                            current_folder_name = extract_attr_value(&e, "n")?.unwrap_or_default();
                            current_folder_type = get_tuning_type_id(&current_folder_name);
                        }
                    }
                }
                Event::Empty(e) => {
                    if skip_depth > 0 {
                        // Skipped non-matching tuning subtree
                    } else if in_g {
                        let el = build_element_from_start(&e)?;
                        register_g_element_if_shared(&el, &mut shared_nodes);
                        if let Some(parent) = g_stack.last_mut() {
                            parent.children.push(XmlNode::Element(el));
                        }
                    } else if let Some(parent) = target_stack.last_mut() {
                        let el = build_element_from_start(&e)?;
                        parent.children.push(XmlNode::Element(el));
                    } else if in_r_folder {
                        let name_bytes = e.name();
                        let tag = name_bytes.as_ref();
                        if (tag == "I" || tag == "M")
                            && element_matches_instance(&e, target_instance)?
                        {
                            let res_type = if tag == "I" {
                                current_folder_type
                            } else {
                                MODULE_TUNING_TYPE
                            };
                            let item_el = build_element_from_start(&e)?;
                            return self.finish_extracted_doc(
                                &item_el,
                                &shared_nodes,
                                res_type,
                                target_instance,
                                &current_folder_name,
                            );
                        }
                    }
                }
                Event::Text(t) => {
                    if skip_depth == 0 {
                        let active_parent = if in_g {
                            g_stack.last_mut()
                        } else {
                            target_stack.last_mut()
                        };
                        if let Some(parent) = active_parent {
                            let s = quick_xml::escape::unescape(&t)
                                .unwrap_or_default()
                                .into_owned();
                            if !s.trim().is_empty() {
                                parent.children.push(XmlNode::Text(s));
                            }
                        }
                    }
                }
                Event::End(e) => {
                    if skip_depth > 0 {
                        skip_depth -= 1;
                    } else if in_g {
                        if let Some(el) = g_stack.pop() {
                            register_g_element_if_shared(&el, &mut shared_nodes);
                            if let Some(parent) = g_stack.last_mut() {
                                parent.children.push(XmlNode::Element(el));
                            }
                        } else {
                            in_g = false;
                        }
                    } else if let Some(el) = target_stack.pop() {
                        if let Some(parent) = target_stack.last_mut() {
                            parent.children.push(XmlNode::Element(el));
                        } else {
                            return self.finish_extracted_doc(
                                &el,
                                &shared_nodes,
                                target_res_type,
                                target_instance,
                                &current_folder_name,
                            );
                        }
                    } else if in_r_folder && e.name().as_ref() == "R" {
                        in_r_folder = false;
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buf.clear();
        }

        Ok(None)
    }

    fn finish_extracted_doc(
        &self,
        item_el: &XmlElement,
        shared_nodes: &HashMap<String, Rc<XmlElement>>,
        res_type: u32,
        instance: u64,
        folder_name: &str,
    ) -> Result<Option<ExtractedTuningDoc>> {
        let resolved = self.resolve_element_rc(item_el, shared_nodes, 0)?;
        let name = resolved.get_attr("n").unwrap_or_default().to_owned();
        let class_name = resolved.get_attr("c").unwrap_or_default().to_owned();
        let instance_type = resolved.get_attr("i").unwrap_or_default().to_owned();

        Ok(Some(ExtractedTuningDoc {
            resource_type: res_type,
            group: self.output_group,
            instance,
            name,
            class_name,
            instance_type,
            folder_name: folder_name.to_owned(),
            root: resolved,
        }))
    }

    pub fn render_tuning_doc<W, X, S>(
        &self,
        doc: &mut ExtractedTuningDoc,
        writer: W,
        xml_lookup: Option<&X>,
        string_lookup: Option<&S>,
    ) -> Result<()>
    where
        W: Write,
        X: XmlNameLookup + ?Sized,
        S: StringLookup + ?Sized,
    {
        if xml_lookup.is_some() || string_lookup.is_some() {
            insert_reference_comments(&mut doc.root, xml_lookup, string_lookup);
        }

        let mut xml_writer = Writer::new_with_indent(writer, char::from(b' '), 2);
        write_element_to_xml(&doc.root, &mut xml_writer)?;
        Ok(())
    }

    pub fn resolve_element(
        &self,
        element: &XmlElement,
        shared_nodes: &HashMap<String, XmlElement>,
    ) -> Result<XmlElement> {
        let rc_map: HashMap<String, Rc<XmlElement>> = shared_nodes
            .iter()
            .map(|(k, v)| (k.clone(), Rc::new(v.clone())))
            .collect();
        self.resolve_element_rc(element, &rc_map, 0)
    }

    fn resolve_element_rc(
        &self,
        element: &XmlElement,
        shared_nodes: &HashMap<String, Rc<XmlElement>>,
        depth: usize,
    ) -> Result<XmlElement> {
        if depth > MAX_XML_RECURSION_DEPTH {
            return Err(XmlProcessError::RecursionLimitExceeded);
        }

        let (name, attributes, source_children) = if element.name == "r" {
            let x_key = element
                .get_attr("x")
                .ok_or(XmlProcessError::MissingTuningAttribute("x"))?;
            let template = shared_nodes
                .get(x_key)
                .ok_or_else(|| XmlProcessError::MissingSharedNode(x_key.to_owned()))?;

            let mut attrs = template.attributes.clone();
            for (k, v) in &element.attributes {
                if k != "x" {
                    if let Some(slot) = attrs.iter_mut().find(|(tk, _)| tk == k) {
                        slot.1.clone_from(v);
                    } else {
                        attrs.push((k.clone(), v.clone()));
                    }
                }
            }
            attrs.retain(|(k, _)| k != "x");
            (template.name.clone(), attrs, &template.children)
        } else {
            (
                element.name.clone(),
                element.attributes.clone(),
                &element.children,
            )
        };

        let mut new_children = Vec::with_capacity(source_children.len());
        for child in source_children {
            match child {
                XmlNode::Element(child_el) => {
                    new_children.push(XmlNode::Element(
                        self.resolve_element_rc(child_el, shared_nodes, depth + 1)?,
                    ));
                }
                other => new_children.push(other.clone()),
            }
        }

        let mut resolved = XmlElement {
            name,
            attributes,
            children: new_children,
        };

        self.attr_normalization.apply(&mut resolved.attributes);

        Ok(resolved)
    }
}

#[inline]
fn register_g_element_if_shared(
    el: &XmlElement,
    shared_nodes: &mut HashMap<String, Rc<XmlElement>>,
) {
    if el.name != "r"
        && let Some(x_val) = el.get_attr("x")
    {
        shared_nodes.insert(x_val.to_owned(), Rc::new(el.clone()));
    }
}

#[inline]
fn element_matches_instance(e: &BytesStart<'_>, target_instance: u64) -> Result<bool> {
    for attr in e.attributes() {
        let attr = attr?;
        if attr.key.as_ref() == "s" {
            return Ok(parse_u64_ascii(attr.value.as_bytes()) == Some(target_instance));
        }
    }
    Ok(false)
}

#[inline]
fn extract_attr_value(e: &BytesStart<'_>, key: &str) -> Result<Option<String>> {
    for attr in e.attributes() {
        let attr = attr?;
        if attr.key.as_ref() == key {
            let val = attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)?
                .into_owned();
            return Ok(Some(val));
        }
    }
    Ok(None)
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
fn push_g_node(
    e: &BytesStart<'_>,
    is_r: bool,
    push_to_stack: bool,
    g_arena: &mut Vec<FlatGNode>,
    g_x_to_node: &mut FxHashMap<u32, u32>,
    g_stack: &mut Vec<u32>,
) -> Result<()> {
    let node_idx = g_arena.len() as u32;
    let (x_key, n_flag) = extract_x_and_n_flag_fast(e)?;
    if !is_r
        && let Some(x_id) = x_key
    {
        g_x_to_node.insert(x_id, node_idx);
    }
    g_arena.push(FlatGNode {
        is_r_tag: is_r,
        x_key,
        n_flag,
        leaf_dep: None,
        children: Vec::new(),
    });
    if let Some(&parent_idx) = g_stack.last() {
        g_arena[parent_idx as usize].children.push(node_idx);
    }
    if push_to_stack {
        g_stack.push(node_idx);
    }
    Ok(())
}

#[inline]
fn register_tuning_header_fast(
    e: &BytesStart<'_>,
    batch: &mut ExtractionBatch,
) -> Result<Option<(u64, u8)>> {
    let mut n_raw: Option<Cow<'_, str>> = None;
    let mut s_raw: Option<Cow<'_, str>> = None;
    let mut c_raw: Option<Cow<'_, str>> = None;
    let mut i_raw: Option<Cow<'_, str>> = None;

    for attr in e.attributes() {
        let attr = attr?;
        match attr.key.as_ref() {
            "n" => n_raw = Some(attr.value),
            "s" => s_raw = Some(attr.value),
            "c" => c_raw = Some(attr.value),
            "i" => i_raw = Some(attr.value),
            _ => {}
        }
    }

    let s_bytes = s_raw.ok_or(XmlProcessError::MissingTuningAttribute("s"))?;
    let n_bytes = n_raw.ok_or(XmlProcessError::MissingTuningAttribute("n"))?;
    let root_n_flag = classify_n_bytes(n_bytes.as_bytes());

    let instance = batch.add_xml_name_bytes(
        n_bytes.as_bytes(),
        s_bytes.as_bytes(),
        c_raw.as_deref().map(str::as_bytes),
        i_raw.as_deref().map(str::as_bytes),
    )?;
    Ok(Some((instance, root_n_flag)))
}

#[inline]
fn extract_x_and_n_flag_fast(e: &BytesStart<'_>) -> Result<(Option<u32>, u8)> {
    let mut x_val = None;
    let mut n_flag = N_FLAG_NONE;
    for attr in e.attributes() {
        let attr = attr?;
        match attr.key.as_ref() {
            "x" => {
                x_val = parse_u64_ascii(attr.value.as_bytes())
                    .and_then(|v| u32::try_from(v).ok());
            }
            "n" => n_flag = classify_n_bytes(attr.value.as_bytes()),
            _ => {}
        }
    }
    Ok((x_val, n_flag))
}

#[inline]
fn build_stream_frame_fast(
    e: &BytesStart<'_>,
    is_r_tag: bool,
    parent_skip: bool,
) -> Result<StreamElementFrame> {
    if parent_skip {
        return Ok(StreamElementFrame {
            is_r_tag,
            x_id: None,
            n_flag: N_FLAG_GROUP_NO_XREF,
            skip_subtree: true,
            ignore_leaf: true,
            has_child_elements: false,
            leaf_dep: None,
        });
    }

    let mut x_id = None;
    let mut n_flag = N_FLAG_NONE;
    let mut skip_subtree = false;
    let mut ignore_leaf = false;

    for attr in e.attributes() {
        let attr = attr?;
        match attr.key.as_ref() {
            "x" if is_r_tag => {
                x_id = parse_u64_ascii(attr.value.as_bytes())
                    .and_then(|v| u32::try_from(v).ok());
            }
            "n" => {
                n_flag = classify_n_bytes(attr.value.as_bytes());
                if n_flag == N_FLAG_GROUP_NO_XREF {
                    skip_subtree = true;
                    ignore_leaf = true;
                } else if n_flag == N_FLAG_LEAF_NO_XREF {
                    ignore_leaf = true;
                }
            }
            _ => {}
        }
    }

    Ok(StreamElementFrame {
        is_r_tag,
        x_id,
        n_flag,
        skip_subtree,
        ignore_leaf,
        has_child_elements: false,
        leaf_dep: None,
    })
}

fn build_flat_shared_summaries(
    g_arena: &[FlatGNode],
    g_x_to_node: &FxHashMap<u32, u32>,
) -> Result<FxHashMap<u32, SharedNodeSummary>> {
    let mut store = FxHashMap::with_capacity_and_hasher(g_x_to_node.len(), FxBuildHasher::default());

    for &x_id in g_x_to_node.keys() {
        ensure_flat_shared_summary(x_id, g_arena, g_x_to_node, &mut store, 0)?;
    }
    Ok(store)
}

fn ensure_flat_shared_summary(
    x_id: u32,
    g_arena: &[FlatGNode],
    g_x_to_node: &FxHashMap<u32, u32>,
    store: &mut FxHashMap<u32, SharedNodeSummary>,
    depth: usize,
) -> Result<()> {
    if depth > MAX_XML_RECURSION_DEPTH {
        return Err(XmlProcessError::RecursionLimitExceeded);
    }
    if store.contains_key(&x_id) {
        return Ok(());
    }

    let &node_idx = g_x_to_node
        .get(&x_id)
        .ok_or_else(|| XmlProcessError::MissingSharedNode(x_id.to_string()))?;
    let node = &g_arena[node_idx as usize];
    let has_element_children = !node.children.is_empty();

    let mut summary = SharedNodeSummary {
        template_n_flag: node.n_flag,
        has_element_children,
        leaf_dep: if has_element_children {
            None
        } else {
            node.leaf_dep
        },
        child_resource_deps: Vec::new(),
        child_translation_deps: Vec::new(),
    };

    if has_element_children {
        for &child_idx in &node.children {
            collect_flat_child_deps(
                child_idx,
                g_arena,
                g_x_to_node,
                store,
                &mut summary.child_resource_deps,
                &mut summary.child_translation_deps,
                depth + 1,
            )?;
        }
    }

    store.insert(x_id, summary);
    Ok(())
}

fn collect_flat_child_deps(
    node_idx: u32,
    g_arena: &[FlatGNode],
    g_x_to_node: &FxHashMap<u32, u32>,
    store: &mut FxHashMap<u32, SharedNodeSummary>,
    res_out: &mut Vec<u64>,
    trans_out: &mut Vec<u32>,
    depth: usize,
) -> Result<()> {
    if depth > MAX_XML_RECURSION_DEPTH {
        return Err(XmlProcessError::RecursionLimitExceeded);
    }

    let node = &g_arena[node_idx as usize];
    if node.is_r_tag {
        let x_id = node
            .x_key
            .ok_or(XmlProcessError::MissingTuningAttribute("x"))?;
        ensure_flat_shared_summary(x_id, g_arena, g_x_to_node, store, depth + 1)?;
        let target_summary = store
            .get(&x_id)
            .ok_or_else(|| XmlProcessError::MissingSharedNode(x_id.to_string()))?;

        target_summary.emit_into_vecs_with_flag(node.n_flag, res_out, trans_out);
        return Ok(());
    }

    if node.n_flag == N_FLAG_GROUP_NO_XREF {
        return Ok(());
    }

    if !node.children.is_empty() {
        for &child_idx in &node.children {
            collect_flat_child_deps(
                child_idx,
                g_arena,
                g_x_to_node,
                store,
                res_out,
                trans_out,
                depth + 1,
            )?;
        }
    } else if node.n_flag != N_FLAG_LEAF_NO_XREF
        && let Some(dep) = node.leaf_dep
    {
        dep.emit_into_vecs(res_out, trans_out);
    }

    Ok(())
}

fn insert_reference_comments<X, S>(
    element: &mut XmlElement,
    xml_lookup: Option<&X>,
    string_lookup: Option<&S>,
) where
    X: XmlNameLookup + ?Sized,
    S: StringLookup + ?Sized,
{
    if let Some(n_attr) = element.get_attr("n")
        && is_group_no_xref_name(n_attr)
    {
        return;
    }

    if element.has_element_children() {
        for child in &mut element.children {
            if let XmlNode::Element(child_el) = child {
                insert_reference_comments(child_el, xml_lookup, string_lookup);
            }
        }
        return;
    }

    if let Some(n_attr) = element.get_attr("n")
        && is_no_xref_name(n_attr)
    {
        return;
    }

    let Some(text) = element.inner_text() else {
        return;
    };

    if let Some(dep) = parse_leaf_dep_bytes(text.as_bytes())
        && let Some(comment) = resolve_leaf_dep_comment(dep, xml_lookup, string_lookup)
    {
        element.children.push(XmlNode::Comment(comment));
    }
}

fn build_element_from_start(e: &BytesStart<'_>) -> Result<XmlElement> {
    let name = e.name().as_ref().to_owned();
    let mut attributes = Vec::new();
    for attr in e.attributes() {
        let attr = attr?;
        let k = attr.key.as_ref().to_owned();
        let v = attr
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)?
            .into_owned();
        attributes.push((k, v));
    }
    Ok(XmlElement {
        name,
        attributes,
        children: Vec::new(),
    })
}

fn write_element_to_xml<W: Write>(el: &XmlElement, writer: &mut Writer<W>) -> Result<()> {
    let mut start = BytesStart::new(el.name.as_str());
    for (k, v) in &el.attributes {
        start.push_attribute((k.as_str(), v.as_str()));
    }

    if el.children.is_empty() {
        writer.write_event(Event::Empty(start))?;
        return Ok(());
    }

    writer.write_event(Event::Start(start))?;
    for child in &el.children {
        match child {
            XmlNode::Element(child_el) => write_element_to_xml(child_el, writer)?,
            XmlNode::Text(text) => {
                writer.write_event(Event::Text(BytesText::new(text)))?;
            }
            XmlNode::Comment(comment) => {
                let bytes_comment = BytesComment::new(comment)
                    .map_err(XmlProcessError::InvalidXmlComment)?;

                writer.write_event(Event::Comment(bytes_comment))?;
            }
        }
    }
    writer.write_event(Event::End(BytesEnd::new(el.name.as_str())))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_fnv1_32_and_relbit_alias() {
        assert_eq!(get_tuning_type_id("relbit"), fnv1_32("relationshipbit"));
        assert_eq!(fnv1_32("trait"), 0xCB5F_DDC7);
        assert_eq!(fnv1_32("action"), 0x0C77_2E27);
    }

    #[test]
    fn test_combined_xml_resolve_and_index_with_i_attribute() {
        let combined_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<c>
  <g>
    <T x="10" n="shared_buff">2002</T>
    <T x="11" n="cost">500</T>
  </g>
  <R n="action">
    <I c="LootActions" i="action" m="interactions.utils.loot" n="loot_Buff_IceCream_HauntedRefresh" s="121333">
      <r x="10" />
      <r x="11" />
      <T n="display_name">0x12345678</T>
    </I>
  </R>
</c>"#;

        let processor =
            CombinedXmlProcessor::new(0x0000_0007, AttributeNormalization::NameThenType);
        let mut batch = ExtractionBatch::for_package("SP03/SimulationFullBuild0.package");
        let count = processor
            .index_combined_xml(Cursor::new(combined_xml.as_bytes()), &mut batch)
            .unwrap();

        assert_eq!(count, 1);
        assert_eq!(batch.xml_names.len(), 1);
        let entry = batch.get_xml_entry(0).unwrap();
        assert_eq!(entry.instance, 121_333);
        assert_eq!(entry.name, "loot_Buff_IceCream_HauntedRefresh");
        assert_eq!(entry.class_name, "LootActions");
        assert_eq!(entry.instance_type, "action");

        assert_eq!(batch.resource_deps.len(), 1);
        assert_eq!(batch.resource_deps[0].source_instance, 121_333);
        assert_eq!(batch.resource_deps[0].target_instance, 2002);

        assert_eq!(batch.translation_deps.len(), 1);
        assert_eq!(batch.translation_deps[0].source_instance, 121_333);
        assert_eq!(batch.translation_deps[0].stbl_key_hash, 0x1234_5678);

        let doc = processor
            .extract_tuning_by_instance(Cursor::new(combined_xml.as_bytes()), 121_333)
            .unwrap()
            .unwrap();
        assert_eq!(doc.instance, 121_333);
        assert_eq!(doc.name, "loot_Buff_IceCream_HauntedRefresh");
        assert_eq!(doc.class_name, "LootActions");
        assert_eq!(doc.instance_type, "action");
    }
}
