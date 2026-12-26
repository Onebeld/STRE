use crate::database::{ExtractionBatch, StringLookup, XmlNameLookup, parse_u64_ascii};
use crate::dbpf::data::sim_data::SimDataFile;
use crate::dbpf::data::utils::RELOFFSET_NULL;
use crate::dbpf::xml_writer::{
    AttributeNormalization, MODULE_TUNING_TYPE, N_FLAG_GROUP_NO_XREF, N_FLAG_LEAF_NO_XREF,
    N_FLAG_NONE, SharedNodeSummary, classify_n_bytes, get_tuning_type_id,
    is_group_no_xref_bytes, is_no_xref_bytes, parse_leaf_dep_bytes, resolve_leaf_dep_comment,
};
use crate::errors::tuning::{Result, TuningError};
use crate::utils::FxHashMap;
use quick_xml::events::{BytesComment, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use serde::{Deserialize, Serialize};
use std::ffi::CStr;
use std::io::{Cursor, Read, Seek, Write};
use std::str::FromStr;

const MAX_BINARY_RECURSION_DEPTH: usize = 256;
const XML_DECLARATION: &[u8] = b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n";

#[derive(Debug, Clone, Copy)]
struct BinaryTableLayout {
    t1_col_offsets: [usize; 3],
    t2_col_offsets: [usize; 2],
    t5_base_offset: u64,
    t5_row_size: u64,
    t5_count: usize,
}

impl BinaryTableLayout {
    #[allow(clippy::cast_possible_truncation)]
    fn from_simdata<R: Read + Seek>(sim_data: &SimDataFile<R>) -> Result<Self> {
        let mut t1_col_offsets = [0usize, 4, 8];
        if let Some(schema1) = sim_data.schema_for_table(1)?
            && schema1.columns.len() >= 3
        {
            t1_col_offsets = [
                schema1.columns[0].offset as usize,
                schema1.columns[1].offset as usize,
                schema1.columns[2].offset as usize,
            ];
        }

        let mut t2_col_offsets = [0usize, 4];
        if let Some(schema2) = sim_data.schema_for_table(2)?
            && schema2.columns.len() >= 2
        {
            t2_col_offsets = [
                schema2.columns[0].offset as usize,
                schema2.columns[1].offset as usize,
            ];
        }

        let t5_base_offset = sim_data.tables[5].aligned_row_data_offset;
        let t5_row_size = u64::from(sim_data.tables[5].row_size).max(4);
        let t5_count = sim_data.tables[5].row_count as usize;

        Ok(Self {
            t1_col_offsets,
            t2_col_offsets,
            t5_base_offset,
            t5_row_size,
            t5_count,
        })
    }
}

#[inline]
fn read_u32_le_slice(data: &[u8], pos: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

#[inline]
fn read_i32_le_slice(data: &[u8], pos: usize) -> Option<i32> {
    let bytes: [u8; 4] = data.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
    Some(i32::from_le_bytes(bytes))
}

#[inline]
fn resolve_rel_slice(data: &[u8], pos: usize) -> Option<usize> {
    let rel = read_i32_le_slice(data, pos)?;
    if rel == RELOFFSET_NULL {
        return None;
    }
    let target = pos.checked_add_signed(rel as isize)?;
    (target <= data.len()).then_some(target)
}

struct RelOffsetIter<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> RelOffsetIter<'a> {
    #[inline]
    const fn new(data: &'a [u8], start_opt: Option<usize>) -> Self {
        Self {
            data,
            pos: match start_opt {
                Some(p) => p,
                None => data.len(),
            },
        }
    }
}

impl Iterator for RelOffsetIter<'_> {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let target = resolve_rel_slice(self.data, self.pos)?;
        self.pos += 4;
        Some(target)
    }
}

struct AttrOffsetIter<'a> {
    inner: RelOffsetIter<'a>,
    t2_col_offsets: [usize; 2],
}

impl Iterator for AttrOffsetIter<'_> {
    type Item = (usize, usize);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let t2_pos = self.inner.next()?;
        let c0 = t2_pos.checked_add(self.t2_col_offsets[0])?;
        let c1 = t2_pos.checked_add(self.t2_col_offsets[1])?;
        let val_row = read_u32_le_slice(self.inner.data, c0)? as usize;
        let name_row = read_u32_le_slice(self.inner.data, c1)? as usize;
        Some((val_row, name_row))
    }
}

/// Indexes a binary `CombinedTuning` (`0x62E94D38`, SimData / `DATA` format) byte slice into `batch`.
pub fn index_combined_tuning_bytes(raw_bytes: &[u8], batch: &mut ExtractionBatch) -> Result<usize> {
    let (mut indexer, root_offset_opt) = FastBinaryCombinedIndexer::from_bytes(raw_bytes)?;
    let Some(root_offset) = root_offset_opt else {
        return Ok(0);
    };
    indexer.index_combined_root(root_offset, batch)
}

/// Extracts and renders a single tuning resource by `target_instance` from a binary `CombinedTuning` byte slice.
pub fn extract_single_tuning_xml_bytes<X, S>(
    raw_bytes: &[u8],
    target_instance: u64,
    attr_norm: AttributeNormalization,
    xml_lookup: Option<&X>,
    string_lookup: Option<&S>,
) -> Result<Option<Vec<u8>>>
where
    X: XmlNameLookup + ?Sized,
    S: StringLookup + ?Sized,
{
    let (mut indexer, root_offset_opt) = FastBinaryCombinedIndexer::from_bytes(raw_bytes)?;
    let Some(root_offset) = root_offset_opt else {
        return Ok(None);
    };
    indexer.extract_single_tuning_xml(
        root_offset,
        target_instance,
        attr_norm,
        xml_lookup,
        string_lookup,
    )
}

/// Extracts a single tuning resource and its resolved `resource_type` from a binary `CombinedTuning` byte slice.
pub fn extract_single_tuning_xml_with_type_bytes<X, S>(
    raw_bytes: &[u8],
    target_instance: u64,
    attr_norm: AttributeNormalization,
    xml_lookup: Option<&X>,
    string_lookup: Option<&S>,
) -> Result<Option<(u32, Vec<u8>)>>
where
    X: XmlNameLookup + ?Sized,
    S: StringLookup + ?Sized,
{
    let (mut indexer, root_offset_opt) = FastBinaryCombinedIndexer::from_bytes(raw_bytes)?;
    let Some(root_offset) = root_offset_opt else {
        return Ok(None);
    };
    indexer.extract_single_tuning_xml_with_type(
        root_offset,
        target_instance,
        attr_norm,
        xml_lookup,
        string_lookup,
    )
}

/// Zero-copy indexer for binary `CombinedTuning` (`0x62E94D38`, SimData / `DATA` format) operating directly on `&[u8]`.
///
/// Walks the binary `Table 1` tree (`<c>`, `<g>`, `<R>`, `<I>`, `<M>`, `<r>`) without serializing to XML
/// or invoking `quick_xml`, borrowing `Table 5` strings directly from `data: &'a [u8]`.
struct FastBinaryCombinedIndexer<'a> {
    data: &'a [u8],
    first_element_offset: usize,
    t1_col_offsets: [usize; 3],
    t2_col_offsets: [usize; 2],
    t5_base: usize,
    t5_row_size: usize,
    /// Cache of attribute `n` classification flags indexed by `Table 5` row (`0` = uncomputed).
    t5_n_flags: Vec<u8>,
    /// Table of shared `<g>` nodes: `x_id -> (table1_node_offset, template_n_flag)`.
    shared_node_offsets: FxHashMap<u32, (usize, u8)>,
    /// Reverse map `table1_node_offset -> x_id` for immediate reuse of nested shared `<g>` nodes.
    offset_to_x_id: FxHashMap<usize, u32>,
    /// Memoized summaries of shared `<g>` nodes, keyed by `x_id`.
    shared_summaries: FxHashMap<u32, SharedNodeSummary>,
}

impl<'a> FastBinaryCombinedIndexer<'a> {
    #[allow(clippy::cast_possible_truncation)]
    fn from_bytes(data: &'a [u8]) -> Result<(Self, Option<usize>)> {
        let mut sim_data = SimDataFile::from_reader(Cursor::new(data), false, false)?;
        if sim_data.tables.len() < 6 {
            return Err(TuningError::InsufficientTables(sim_data.tables.len()));
        }

        let row0 = sim_data.read_row(0, 0)?;
        let first_element = row0[1].as_object_ref()?;
        let top_element = row0[2].as_object_ref()?;

        let t1_base = sim_data.tables[1].aligned_row_data_offset as usize;
        let first_element_offset =
            first_element.target_offset().unwrap_or(t1_base as u64) as usize;
        let layout = BinaryTableLayout::from_simdata(&sim_data)?;
        let root_offset = top_element.target_offset().map(|o| o as usize);

        Ok((
            Self {
                data,
                first_element_offset,
                t1_col_offsets: layout.t1_col_offsets,
                t2_col_offsets: layout.t2_col_offsets,
                t5_base: layout.t5_base_offset as usize,
                t5_row_size: layout.t5_row_size as usize,
                t5_n_flags: vec![0; layout.t5_count],
                shared_node_offsets: FxHashMap::default(),
                offset_to_x_id: FxHashMap::default(),
                shared_summaries: FxHashMap::default(),
            },
            root_offset,
        ))
    }

    #[inline]
    fn children(&self, child_pos: Option<usize>) -> RelOffsetIter<'a> {
        RelOffsetIter::new(self.data, child_pos)
    }

    #[inline]
    fn attrs(&self, attrs_pos: Option<usize>) -> AttrOffsetIter<'a> {
        AttrOffsetIter {
            inner: RelOffsetIter::new(self.data, attrs_pos),
            t2_col_offsets: self.t2_col_offsets,
        }
    }

    #[inline]
    fn read_t1_node(&self, offset: usize) -> Result<(Option<usize>, usize, Option<usize>)> {
        let c0 = offset
            .checked_add(self.t1_col_offsets[0])
            .ok_or(TuningError::OutOfBounds)?;
        let c1 = offset
            .checked_add(self.t1_col_offsets[1])
            .ok_or(TuningError::OutOfBounds)?;
        let c2 = offset
            .checked_add(self.t1_col_offsets[2])
            .ok_or(TuningError::OutOfBounds)?;

        let child_pos = resolve_rel_slice(self.data, c0);
        let text_row = read_u32_le_slice(self.data, c1).ok_or(TuningError::OutOfBounds)? as usize;
        let attrs_pos = resolve_rel_slice(self.data, c2);
        Ok((child_pos, text_row, attrs_pos))
    }

    #[inline]
    const fn is_text_node(
        &self,
        offset: usize,
        child_pos: Option<usize>,
        attrs_pos: Option<usize>,
    ) -> bool {
        offset < self.first_element_offset && child_pos.is_none() && attrs_pos.is_none()
    }

    /// Returns the ASCII character if the `Table 5` string at `row_num` is exactly 1 byte long
    /// (`data[str_start + 1] == 0`), or `0` otherwise.
    #[inline]
    fn get_t5_single_char(&self, row_num: usize) -> u8 {
        let Some(row_pos) = self.t5_base.checked_add(row_num.saturating_mul(self.t5_row_size))
        else {
            return 0;
        };
        let str_start = resolve_rel_slice(self.data, row_pos).unwrap_or(row_pos);
        if let Some(&[ch, 0]) = self.data.get(str_start..str_start.saturating_add(2)) {
            ch
        } else {
            0
        }
    }

    /// Returns the byte slice of a `Table 5` string using `CStr::from_bytes_until_nul` (`memchr`).
    #[inline]
    fn get_t5_bytes(&self, row_num: usize) -> &'a [u8] {
        let Some(row_pos) = self.t5_base.checked_add(row_num.saturating_mul(self.t5_row_size))
        else {
            return &[];
        };
        if row_pos.saturating_add(4) > self.data.len() {
            return &[];
        }
        let str_start = resolve_rel_slice(self.data, row_pos).unwrap_or(row_pos);
        let Some(tail) = self.data.get(str_start..) else {
            return &[];
        };
        match CStr::from_bytes_until_nul(tail) {
            Ok(cstr) => cstr.to_bytes(),
            Err(_) => tail,
        }
    }

    #[inline]
    fn get_n_flag(&mut self, val_row: usize) -> u8 {
        if val_row < self.t5_n_flags.len() {
            let cached = self.t5_n_flags[val_row];
            if cached != 0 {
                return cached;
            }
            let bytes = self.get_t5_bytes(val_row);
            let flag = classify_n_bytes(bytes);
            self.t5_n_flags[val_row] = flag;
            flag
        } else {
            classify_n_bytes(self.get_t5_bytes(val_row))
        }
    }

    #[inline]
    fn extract_x_and_n_flag(&mut self, attrs_offset: usize) -> (Option<u32>, u8) {
        let mut x_id = None;
        let mut n_flag = N_FLAG_NONE;

        for (val_row, name_row) in self.attrs(Some(attrs_offset)) {
            match self.get_t5_single_char(name_row) {
                b'x' => {
                    let val_bytes = self.get_t5_bytes(val_row);
                    x_id = parse_u64_ascii(val_bytes).and_then(|v| u32::try_from(v).ok());
                }
                b'n' => {
                    n_flag = self.get_n_flag(val_row);
                }
                _ => {}
            }
        }
        (x_id, n_flag)
    }

    #[inline]
    fn extract_n_flag_only(&mut self, attrs_offset: usize) -> u8 {
        for (val_row, name_row) in self.attrs(Some(attrs_offset)) {
            if self.get_t5_single_char(name_row) == b'n' {
                return self.get_n_flag(val_row);
            }
        }
        N_FLAG_NONE
    }

    /// Walks the `<g>` subtree in `Table 1` and registers offsets of non-`<r>` nodes that carry an `x` attribute.
    fn collect_g_shared_offsets(&mut self, node_offset: usize, depth: usize) -> Result<()> {
        if depth > MAX_BINARY_RECURSION_DEPTH {
            return Err(TuningError::RecursionLimitExceeded);
        }

        let (child_pos, text_row, attrs_pos) = self.read_t1_node(node_offset)?;
        if self.is_text_node(node_offset, child_pos, attrs_pos) {
            return Ok(());
        }

        if self.get_t5_single_char(text_row) != b'r'
            && let Some(a_pos) = attrs_pos
        {
            let (x_opt, n_flag) = self.extract_x_and_n_flag(a_pos);
            if let Some(x_id) = x_opt {
                self.shared_node_offsets.insert(x_id, (node_offset, n_flag));
                self.offset_to_x_id.insert(node_offset, x_id);
            }
        }

        for child_offset in self.children(child_pos) {
            self.collect_g_shared_offsets(child_offset, depth + 1)?;
        }
        Ok(())
    }

    /// Computes the summary for shared node `x_id` in place without cloning `SharedNodeSummary`.
    fn ensure_shared_summary(&mut self, x_id: u32, depth: usize) -> Result<()> {
        if depth > MAX_BINARY_RECURSION_DEPTH {
            return Err(TuningError::RecursionLimitExceeded);
        }
        if self.shared_summaries.contains_key(&x_id) {
            return Ok(());
        }

        let &(node_offset, template_n_flag) = self
            .shared_node_offsets
            .get(&x_id)
            .ok_or(TuningError::MissingBinarySharedNode(x_id))?;

        let (child_pos, _text_row, _attrs_pos) = self.read_t1_node(node_offset)?;

        let mut has_element_children = false;
        let mut leaf_dep = None;
        let mut child_resource_deps = Vec::new();
        let mut child_translation_deps = Vec::new();

        for child_offset in self.children(child_pos) {
            let (c_child, c_text_row, c_attrs) = self.read_t1_node(child_offset)?;
            if self.is_text_node(child_offset, c_child, c_attrs) {
                if !has_element_children && leaf_dep.is_none() {
                    let text_bytes = self.get_t5_bytes(c_text_row);
                    leaf_dep = parse_leaf_dep_bytes(text_bytes);
                }
            } else {
                has_element_children = true;
                leaf_dep = None;
                self.collect_shared_child_deps(
                    child_offset,
                    c_child,
                    c_text_row,
                    c_attrs,
                    &mut child_resource_deps,
                    &mut child_translation_deps,
                    depth + 1,
                )?;
            }
        }

        let summary = SharedNodeSummary {
            template_n_flag,
            has_element_children,
            leaf_dep,
            child_resource_deps,
            child_translation_deps,
        };

        self.shared_summaries.insert(x_id, summary);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_shared_child_deps(
        &mut self,
        node_offset: usize,
        child_pos: Option<usize>,
        text_row: usize,
        attrs_pos: Option<usize>,
        res_out: &mut Vec<u64>,
        trans_out: &mut Vec<u32>,
        depth: usize,
    ) -> Result<()> {
        if depth > MAX_BINARY_RECURSION_DEPTH {
            return Err(TuningError::RecursionLimitExceeded);
        }

        if self.get_t5_single_char(text_row) == b'r' {
            let (x_opt, override_n_flag) =
                attrs_pos.map_or((None, N_FLAG_NONE), |a| self.extract_x_and_n_flag(a));
            if let Some(x_id) = x_opt {
                self.ensure_shared_summary(x_id, depth + 1)?;
                let target_summary = self
                    .shared_summaries
                    .get(&x_id)
                    .ok_or(TuningError::MissingBinarySharedNode(x_id))?;
                target_summary.emit_into_vecs_with_flag(override_n_flag, res_out, trans_out);
            }
            return Ok(());
        }

        if let Some(&child_x_id) = self.offset_to_x_id.get(&node_offset) {
            self.ensure_shared_summary(child_x_id, depth + 1)?;
            let target_summary = self
                .shared_summaries
                .get(&child_x_id)
                .ok_or(TuningError::MissingBinarySharedNode(child_x_id))?;
            target_summary.emit_into_vecs_with_flag(N_FLAG_NONE, res_out, trans_out);
            return Ok(());
        }

        let n_flag = attrs_pos.map_or(N_FLAG_NONE, |a| self.extract_n_flag_only(a));
        if n_flag == N_FLAG_GROUP_NO_XREF {
            return Ok(());
        }

        let mut has_element_children = false;
        let mut first_text_row = None;

        for child_offset in self.children(child_pos) {
            let (c_child, c_text_row, c_attrs) = self.read_t1_node(child_offset)?;
            if self.is_text_node(child_offset, c_child, c_attrs) {
                if first_text_row.is_none() {
                    first_text_row = Some(c_text_row);
                }
            } else {
                has_element_children = true;
                self.collect_shared_child_deps(
                    child_offset,
                    c_child,
                    c_text_row,
                    c_attrs,
                    res_out,
                    trans_out,
                    depth + 1,
                )?;
            }
        }

        if !has_element_children
            && n_flag != N_FLAG_LEAF_NO_XREF
            && let Some(t_row) = first_text_row
            && let Some(dep) = parse_leaf_dep_bytes(self.get_t5_bytes(t_row))
        {
            dep.emit_into_vecs(res_out, trans_out);
        }

        Ok(())
    }

    /// Registers an `<I>` / `<M>` header in `batch` and returns `(instance_id, root_n_flag)`.
    #[inline]
    fn register_tuning_item(
        &mut self,
        attrs_pos: Option<usize>,
        batch: &mut ExtractionBatch,
    ) -> Result<Option<(u64, u8)>> {
        let Some(a_pos) = attrs_pos else {
            return Ok(None);
        };

        let mut n_row: Option<usize> = None;
        let mut s_row: Option<usize> = None;
        let mut c_row: Option<usize> = None;
        let mut i_row: Option<usize> = None;

        for (val_row, name_row) in self.attrs(Some(a_pos)) {
            match self.get_t5_single_char(name_row) {
                b'n' => n_row = Some(val_row),
                b's' => s_row = Some(val_row),
                b'c' => c_row = Some(val_row),
                b'i' => i_row = Some(val_row),
                _ => {}
            }
        }

        let (Some(nr), Some(sr)) = (n_row, s_row) else {
            return Ok(None);
        };

        let n_flag = self.get_n_flag(nr);
        let n_bytes = self.get_t5_bytes(nr);
        let s_bytes = self.get_t5_bytes(sr);
        let c_bytes = c_row.map(|cr| self.get_t5_bytes(cr));
        let i_bytes = i_row.map(|ir| self.get_t5_bytes(ir));

        let instance = batch.add_xml_name_bytes(n_bytes, s_bytes, c_bytes, i_bytes)?;
        Ok(Some((instance, n_flag)))
    }

    /// Recursively walks a child node inside `<I>` / `<M>` under `<R>` and records its dependencies in `batch`.
    fn index_r_element(
        &mut self,
        child_pos: Option<usize>,
        text_row: usize,
        attrs_pos: Option<usize>,
        source_instance: u64,
        batch: &mut ExtractionBatch,
        depth: usize,
    ) -> Result<()> {
        if depth > MAX_BINARY_RECURSION_DEPTH {
            return Err(TuningError::RecursionLimitExceeded);
        }

        if self.get_t5_single_char(text_row) == b'r' {
            let (x_opt, override_n_flag) =
                attrs_pos.map_or((None, N_FLAG_NONE), |a| self.extract_x_and_n_flag(a));
            if let Some(x_id) = x_opt {
                self.ensure_shared_summary(x_id, 0)?;
                let summary = self
                    .shared_summaries
                    .get(&x_id)
                    .ok_or(TuningError::MissingBinarySharedNode(x_id))?;
                summary.emit_into_batch_with_flag(override_n_flag, source_instance, batch);
            }
            return Ok(());
        }

        let n_flag = attrs_pos.map_or(N_FLAG_NONE, |a| self.extract_n_flag_only(a));
        if n_flag == N_FLAG_GROUP_NO_XREF {
            return Ok(());
        }

        let mut has_element_children = false;
        let mut first_text_row = None;

        for child_offset in self.children(child_pos) {
            let (c_child, c_text_row, c_attrs) = self.read_t1_node(child_offset)?;
            if self.is_text_node(child_offset, c_child, c_attrs) {
                if first_text_row.is_none() {
                    first_text_row = Some(c_text_row);
                }
            } else {
                has_element_children = true;
                self.index_r_element(
                    c_child,
                    c_text_row,
                    c_attrs,
                    source_instance,
                    batch,
                    depth + 1,
                )?;
            }
        }

        if !has_element_children
            && n_flag != N_FLAG_LEAF_NO_XREF
            && let Some(t_row) = first_text_row
            && let Some(dep) = parse_leaf_dep_bytes(self.get_t5_bytes(t_row))
        {
            dep.emit_into_batch(source_instance, batch);
        }

        Ok(())
    }

    fn index_g_section(&mut self, g_children_opt: Option<usize>) -> Result<()> {
        for g_item_offset in self.children(g_children_opt) {
            self.collect_g_shared_offsets(g_item_offset, 0)?;
        }
        self.shared_summaries.reserve(self.shared_node_offsets.len());
        Ok(())
    }

    fn index_r_section(
        &mut self,
        r_children_opt: Option<usize>,
        batch: &mut ExtractionBatch,
    ) -> Result<usize> {
        let mut indexed_count = 0usize;

        for item_offset in self.children(r_children_opt) {
            let (item_children_opt, item_text_row, item_attrs_opt) =
                self.read_t1_node(item_offset)?;
            if self.is_text_node(item_offset, item_children_opt, item_attrs_opt) {
                continue;
            }

            let item_tag = self.get_t5_single_char(item_text_row);
            if (item_tag == b'I' || item_tag == b'M')
                && let Some((source_instance, root_n_flag)) =
                    self.register_tuning_item(item_attrs_opt, batch)?
            {
                indexed_count += 1;
                if root_n_flag != N_FLAG_GROUP_NO_XREF {
                    for child_offset in self.children(item_children_opt) {
                        let (cc, ct, ca) = self.read_t1_node(child_offset)?;
                        if !self.is_text_node(child_offset, cc, ca) {
                            self.index_r_element(cc, ct, ca, source_instance, batch, 0)?;
                        }
                    }
                }
            }
        }

        Ok(indexed_count)
    }

    fn index_combined_root(
        &mut self,
        root_offset: usize,
        batch: &mut ExtractionBatch,
    ) -> Result<usize> {
        let (root_children_opt, _, _) = self.read_t1_node(root_offset)?;
        let mut indexed_count = 0usize;

        for section_offset in self.children(root_children_opt) {
            let (sec_children_opt, sec_text_row, sec_attrs_opt) =
                self.read_t1_node(section_offset)?;
            if self.is_text_node(section_offset, sec_children_opt, sec_attrs_opt) {
                continue;
            }

            match self.get_t5_single_char(sec_text_row) {
                b'g' => self.index_g_section(sec_children_opt)?,
                b'R' => indexed_count += self.index_r_section(sec_children_opt, batch)?,
                _ => {}
            }
        }

        Ok(indexed_count)
    }

    #[inline]
    fn matches_instance_s(&self, attrs_pos: Option<usize>, target_instance: u64) -> bool {
        for (val_row, name_row) in self.attrs(attrs_pos) {
            if self.get_t5_single_char(name_row) == b's' {
                return parse_u64_ascii(self.get_t5_bytes(val_row)) == Some(target_instance);
            }
        }
        false
    }

    fn find_target_item_in_r(&self, r_children_opt: Option<usize>, target_instance: u64) -> Result<Option<(usize, u8)>> {
        for item_offset in self.children(r_children_opt) {
            let (item_children_opt, item_text_row, item_attrs_opt) =
                self.read_t1_node(item_offset)?;
            if self.is_text_node(item_offset, item_children_opt, item_attrs_opt) {
                continue;
            }

            let item_tag = self.get_t5_single_char(item_text_row);
            if (item_tag == b'I' || item_tag == b'M')
                && self.matches_instance_s(item_attrs_opt, target_instance)
            {
                return Ok(Some((item_offset, item_tag)));
            }
        }
        Ok(None)
    }

    fn extract_r_folder_name(&self, attrs_pos: Option<usize>) -> String {
        for (val_row, name_row) in self.attrs(attrs_pos) {
            if self.get_t5_single_char(name_row) == b'n' {
                return String::from_utf8_lossy(self.get_t5_bytes(val_row)).into_owned();
            }
        }
        String::new()
    }

    fn extract_single_tuning_xml<X, S>(
        &mut self,
        root_offset: usize,
        target_instance: u64,
        attr_norm: AttributeNormalization,
        xml_lookup: Option<&X>,
        string_lookup: Option<&S>,
    ) -> Result<Option<Vec<u8>>>
    where
        X: XmlNameLookup + ?Sized,
        S: StringLookup + ?Sized,
    {
        Ok(self
            .extract_single_tuning_xml_with_type(
                root_offset,
                target_instance,
                attr_norm,
                xml_lookup,
                string_lookup,
            )?
            .map(|(_, bytes)| bytes))
    }

    fn extract_single_tuning_xml_with_type<X, S>(
        &mut self,
        root_offset: usize,
        target_instance: u64,
        attr_norm: AttributeNormalization,
        xml_lookup: Option<&X>,
        string_lookup: Option<&S>,
    ) -> Result<Option<(u32, Vec<u8>)>>
    where
        X: XmlNameLookup + ?Sized,
        S: StringLookup + ?Sized,
    {
        let (root_children_opt, _, _) = self.read_t1_node(root_offset)?;
        let mut g_section_children_pos: Option<usize> = None;

        for section_offset in self.children(root_children_opt) {
            let (sec_children_opt, sec_text_row, sec_attrs_opt) =
                self.read_t1_node(section_offset)?;
            if self.is_text_node(section_offset, sec_children_opt, sec_attrs_opt) {
                continue;
            }

            match self.get_t5_single_char(sec_text_row) {
                b'g' => {
                    g_section_children_pos = sec_children_opt;
                }
                b'R' => {
                    if let Some((item_offset, item_tag)) =
                        self.find_target_item_in_r(sec_children_opt, target_instance)?
                    {
                        let resource_type = if item_tag == b'M' {
                            MODULE_TUNING_TYPE
                        } else {
                            let folder = self.extract_r_folder_name(sec_attrs_opt);
                            get_tuning_type_id(&folder)
                        };

                        // Target found: index <g> offsets, then render XML.
                        self.index_g_section(g_section_children_pos)?;

                        let mut out = Vec::with_capacity(4096);
                        out.extend_from_slice(XML_DECLARATION);
                        let mut xml_writer = Writer::new_with_indent(&mut out, char::from(b' '), 2);
                        self.write_resolved_binary_node(
                            item_offset,
                            false,
                            attr_norm,
                            xml_lookup,
                            string_lookup,
                            &mut xml_writer,
                            0,
                        )?;
                        return Ok(Some((resource_type, out)));
                    }
                }
                _ => {}
            }
        }

        Ok(None)
    }

    fn collect_non_x_attrs(&self, attrs_pos: Option<usize>) -> Vec<(&'a [u8], &'a [u8])> {
        let mut attrs = Vec::new();
        for (val_row, name_row) in self.attrs(attrs_pos) {
            let k = self.get_t5_bytes(name_row);
            if k != b"x" {
                attrs.push((k, self.get_t5_bytes(val_row)));
            }
        }
        attrs
    }

    #[allow(clippy::type_complexity)]
    fn resolve_binary_node_tag_and_attrs(
        &self,
        text_row: usize,
        attrs_pos: Option<usize>,
        child_pos: Option<usize>,
    ) -> Result<(&'a [u8], Vec<(&'a [u8], &'a [u8])>, Option<usize>)> {
        if self.get_t5_single_char(text_row) != b'r' {
            let attrs = self.collect_non_x_attrs(attrs_pos);
            return Ok((self.get_t5_bytes(text_row), attrs, child_pos));
        }

        let mut x_id_opt = None;
        let mut r_overrides: Vec<(&'a [u8], &'a [u8])> = Vec::new();
        for (val_row, name_row) in self.attrs(attrs_pos) {
            let k = self.get_t5_bytes(name_row);
            let v = self.get_t5_bytes(val_row);
            if k == b"x" {
                x_id_opt = parse_u64_ascii(v).and_then(|id| u32::try_from(id).ok());
            } else {
                r_overrides.push((k, v));
            }
        }

        let x_id = x_id_opt.ok_or(TuningError::MissingBinarySharedNode(0))?;
        let &(tpl_offset, _) = self
            .shared_node_offsets
            .get(&x_id)
            .ok_or(TuningError::MissingBinarySharedNode(x_id))?;
        let (tpl_child_pos, tpl_text_row, tpl_attrs_pos) = self.read_t1_node(tpl_offset)?;

        let mut attrs = self.collect_non_x_attrs(tpl_attrs_pos);
        for (rk, rv) in r_overrides {
            if let Some(slot) = attrs.iter_mut().find(|(k, _)| *k == rk) {
                slot.1 = rv;
            } else {
                attrs.push((rk, rv));
            }
        }

        Ok((self.get_t5_bytes(tpl_text_row), attrs, tpl_child_pos))
    }

    #[allow(clippy::too_many_arguments)]
    fn write_resolved_binary_node<W, X, S>(
        &self,
        node_offset: usize,
        mut parent_no_xref: bool,
        attr_norm: AttributeNormalization,
        xml_lookup: Option<&X>,
        string_lookup: Option<&S>,
        writer: &mut Writer<W>,
        depth: usize,
    ) -> Result<()>
    where
        W: Write,
        X: XmlNameLookup + ?Sized,
        S: StringLookup + ?Sized,
    {
        if depth > MAX_BINARY_RECURSION_DEPTH {
            return Err(TuningError::RecursionLimitExceeded);
        }

        let (child_pos, text_row, attrs_pos) = self.read_t1_node(node_offset)?;
        let (tag_bytes, mut attrs, effective_child_pos) =
            self.resolve_binary_node_tag_and_attrs(text_row, attrs_pos, child_pos)?;

        attr_norm.apply(&mut attrs);

        let mut leaf_no_xref = parent_no_xref;
        if let Some((_, n_val)) = attrs.iter().find(|(k, _)| *k == b"n") {
            if is_group_no_xref_bytes(n_val) {
                parent_no_xref = true;
                leaf_no_xref = true;
            } else if is_no_xref_bytes(n_val) {
                leaf_no_xref = true;
            }
        }

        let tag_str = std::str::from_utf8(tag_bytes).unwrap_or("");
        let mut start = BytesStart::new(tag_str);
        for &(k, v) in &attrs {
            if let (Ok(k_str), Ok(v_str)) = (std::str::from_utf8(k), std::str::from_utf8(v)) {
                start.push_attribute((k_str, v_str));
            } else {
                start.push_attribute((
                    String::from_utf8_lossy(k).as_ref(),
                    String::from_utf8_lossy(v).as_ref(),
                ));
            }
        }

        let Some(c_pos) = effective_child_pos else {
            writer
                .write_event(Event::Empty(start))
                .map_err(TuningError::Io)?;
            return Ok(());
        };

        writer
            .write_event(Event::Start(start))
            .map_err(TuningError::Io)?;

        let mut has_element_children = false;
        let mut first_text_bytes: Option<&'a [u8]> = None;

        for child_offset in self.children(Some(c_pos)) {
            let (cc, ct, ca) = self.read_t1_node(child_offset)?;
            if self.is_text_node(child_offset, cc, ca) {
                let t_bytes = self.get_t5_bytes(ct);
                if first_text_bytes.is_none() {
                    first_text_bytes = Some(t_bytes);
                }
                if let Ok(t_str) = std::str::from_utf8(t_bytes) {
                    writer
                        .write_event(Event::Text(BytesText::new(t_str)))
                        .map_err(TuningError::Io)?;
                } else {
                    let t_str = String::from_utf8_lossy(t_bytes);
                    writer
                        .write_event(Event::Text(BytesText::new(&t_str)))
                        .map_err(TuningError::Io)?;
                }
            } else {
                has_element_children = true;
                self.write_resolved_binary_node(
                    child_offset,
                    parent_no_xref,
                    attr_norm,
                    xml_lookup,
                    string_lookup,
                    writer,
                    depth + 1,
                )?;
            }
        }

        if !has_element_children
            && !leaf_no_xref
            && let Some(t_bytes) = first_text_bytes
            && let Some(dep) = parse_leaf_dep_bytes(t_bytes)
            && let Some(comment) = resolve_leaf_dep_comment(dep, xml_lookup, string_lookup)
        {
            let bytes_comment = BytesComment::new(&comment)
                .map_err(TuningError::InvalidXmlComment)?;
            
            writer
                .write_event(Event::Comment(bytes_comment))
                .map_err(TuningError::Io)?;
        }

        writer
            .write_event(Event::End(BytesEnd::new(tag_str)))
            .map_err(TuningError::Io)?;
        Ok(())
    }

    /// Extracts the `name` attribute from the root element in `Table 1`.
    fn extract_root_name_attr(&self, root_offset: usize) -> Option<String> {
        let (_child_pos, _text_row, attrs_pos) = self.read_t1_node(root_offset).ok()?;
        for (val_row, name_row) in self.attrs(attrs_pos) {
            if self.get_t5_bytes(name_row) == b"name" {
                let val_bytes = self.get_t5_bytes(val_row);
                return Some(String::from_utf8_lossy(val_bytes).into_owned());
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum NamingConvention {
    /// `S4_<Type>_00000000_<Instance>.xml`
    TgiOnly,
    /// `S4_<Type>_00000000_<Instance>_<Name>.xml`
    #[default]
    TgiName,
    /// `<Name>.xml`
    NameOnly,
    /// `0x00000000!0x<Instance>.0x<Type>`
    Native,
    /// `<Type>!00000000!<Instance>.<Name>.AsmJazz.xml`
    S4PeAsmJazz,
}

impl NamingConvention {
    #[must_use]
    pub fn format_filename(&self, resource_type: u32, instance: u64, name: &str) -> String {
        match self {
            Self::TgiOnly => format!("S4_{resource_type:08X}_00000000_{instance:016X}.xml"),
            Self::TgiName => {
                format!("S4_{resource_type:08X}_00000000_{instance:016X}_{name}.xml")
            }
            Self::NameOnly => format!("{name}.xml"),
            Self::Native => format!("0x00000000!0x{instance:016x}.0x{resource_type:08x}"),
            Self::S4PeAsmJazz => {
                format!("{resource_type:08x}!00000000!{instance:016x}.{name}.AsmJazz.xml")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TgiKey {
    pub resource_type: u32,
    pub group: u32,
    pub instance: u64,
}

impl FromStr for TgiKey {
    type Err = TuningError;

    fn from_str(s: &str) -> Result<Self> {
        let mut parts = s.split('_');
        let (Some(t_str), Some(g_str), Some(i_str), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(TuningError::InvalidTgiFormat(s.to_owned()));
        };
        if t_str.len() != 8 || g_str.len() != 8 || i_str.is_empty() {
            return Err(TuningError::InvalidTgiFormat(s.to_owned()));
        }
        let resource_type = u32::from_str_radix(t_str, 16)
            .map_err(|_| TuningError::InvalidTgiFormat(s.to_owned()))?;
        let group = u32::from_str_radix(g_str, 16)
            .map_err(|_| TuningError::InvalidTgiFormat(s.to_owned()))?;
        let instance = u64::from_str_radix(i_str, 16)
            .map_err(|_| TuningError::InvalidTgiFormat(s.to_owned()))?;
        Ok(Self {
            resource_type,
            group,
            instance,
        })
    }
}

pub struct JazzProcessor {
    pub tgi: TgiKey,
}

impl JazzProcessor {
    #[must_use]
    pub const fn new(tgi: TgiKey) -> Self {
        Self { tgi }
    }

    pub fn index_bytes(&self, raw_bytes: &[u8], batch: &mut ExtractionBatch) -> Result<String> {
        let root_name = if raw_bytes.starts_with(b"DATA") {
            let (indexer, root_opt) = FastBinaryCombinedIndexer::from_bytes(raw_bytes)?;
            let root_offset = root_opt.ok_or(TuningError::MissingJazzRootName)?;
            indexer
                .extract_root_name_attr(root_offset)
                .ok_or(TuningError::MissingJazzRootName)?
        } else {
            extract_root_name_attribute(raw_bytes)?.ok_or(TuningError::MissingJazzRootName)?
        };

        batch.add_jazz_xml_name(&root_name, self.tgi.instance)?;
        Ok(root_name)
    }

    pub fn index_into_batch<R: Read + Seek>(
        &self,
        mut reader: R,
        batch: &mut ExtractionBatch,
    ) -> Result<String> {
        let mut raw_bytes = Vec::new();
        reader.read_to_end(&mut raw_bytes)?;
        self.index_bytes(&raw_bytes, batch)
    }

    pub fn render_xml_bytes<R: Read + Seek>(&self, mut reader: R) -> Result<Vec<u8>> {
        let mut raw_bytes = Vec::new();
        reader.read_to_end(&mut raw_bytes)?;
        if raw_bytes.starts_with(b"DATA") {
            let (indexer, root_opt) = FastBinaryCombinedIndexer::from_bytes(&raw_bytes)?;
            let root_offset = root_opt.ok_or(TuningError::MissingJazzRootName)?;
            let mut out = Vec::with_capacity(4096);
            out.extend_from_slice(XML_DECLARATION);
            let mut xml_writer = Writer::new_with_indent(&mut out, char::from(b' '), 2);
            indexer.write_resolved_binary_node(
                root_offset,
                false,
                AttributeNormalization::None,
                None::<&std::collections::HashMap<u64, (String, String)>>,
                None::<&std::collections::HashMap<u32, String>>,
                &mut xml_writer,
                0,
            )?;
            Ok(out)
        } else {
            Ok(raw_bytes)
        }
    }
}

fn extract_root_name_attribute(xml_bytes: &[u8]) -> Result<Option<String>> {
    let mut reader = Reader::from_reader(Cursor::new(xml_bytes));
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                for attr in e.attributes().flatten() {
                    if attr.key.as_ref() == "name" {
                        return Ok(Some(attr.value.into_owned()));
                    }
                }
                return Ok(None);
            }
            Ok(Event::Eof) | Err(_) => return Ok(None),
            _ => {}
        }
        buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tgi_key_from_str_valid_and_invalid() {
        let valid: TgiKey = "02D5DF13_00000000_0000000000012345".parse().unwrap();
        assert_eq!(valid.resource_type, 0x02D5_DF13);
        assert_eq!(valid.group, 0);
        assert_eq!(valid.instance, 0x12345);

        // Must not panic on multibyte UTF-8 characters
        assert!("éééééééé_00000000_1".parse::<TgiKey>().is_err());
        assert!("02D5DF13-00000000-0000000000012345".parse::<TgiKey>().is_err());
    }

    #[test]
    fn test_resolve_rel_slice_bounds() {
        let data = [0u8; 8];
        // Negative offset (-4) from pos 0 should return None, not wrap around usize
        let mut neg_buf = [0u8; 8];
        neg_buf[0..4].copy_from_slice(&(-4i32).to_le_bytes());
        assert_eq!(resolve_rel_slice(&neg_buf, 0), None);
        assert_eq!(resolve_rel_slice(&data, 0), Some(0));
    }

    #[test]
    fn test_naming_convention_format_filename() {
        assert_eq!(
            NamingConvention::TgiOnly.format_filename(0x0C77_2E27, 0x1234, "loot_Test"),
            "S4_0C772E27_00000000_0000000000001234.xml"
        );
        assert_eq!(
            NamingConvention::TgiName.format_filename(0x0C77_2E27, 0x1234, "loot_Test"),
            "S4_0C772E27_00000000_0000000000001234_loot_Test.xml"
        );
        assert_eq!(
            NamingConvention::NameOnly.format_filename(0x0C77_2E27, 0x1234, "loot_Test"),
            "loot_Test.xml"
        );
        assert_eq!(
            NamingConvention::Native.format_filename(0x0C77_2E27, 0x1234, "loot_Test"),
            "0x00000000!0x0000000000001234.0x0c772e27"
        );
        assert_eq!(
            NamingConvention::S4PeAsmJazz.format_filename(0x02D5_DF13, 0x1234, "jazz_Test"),
            "02d5df13!00000000!0000000000001234.jazz_Test.AsmJazz.xml"
        );
    }
}
