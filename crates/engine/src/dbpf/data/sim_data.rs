use crate::dbpf::data::types::{
    CellValue, DataType, HashedStringRef, ObjectRef, ResourceKey, Row, Schema, SchemaColumn,
    SimDataHeader, StringRef, TableData, TableInfo, Vector2, Vector3, Vector4, VectorRef,
};
use crate::dbpf::data::utils::resolve_rel_offset;
use crate::errors::sim_data::{Result, SimDataError};
use binrw::BinRead;
use binrw::{NullString, PosValue, binread};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

#[binread]
#[br(little)]
#[derive(Debug, Clone)]
struct RawTableInfo {
    name_offset: PosValue<i32>,
    name_hash: u32,
    schema_offset: PosValue<i32>,
    data_type: u32,
    row_size: u32,
    row_offset: PosValue<i32>,
    row_count: u32,
}

#[binread]
#[br(little)]
#[derive(Debug, Clone)]
struct RawSchemaColumn {
    name_offset: PosValue<i32>,
    name_hash: u32,
    data_type: DataType,
    flags: u16,
    offset: u32,
    schema_offset: i32,
}

#[binread]
#[br(little)]
#[derive(Debug, Clone)]
struct RawSchema {
    name_offset: PosValue<i32>,
    name_hash: u32,
    schema_hash: u32,
    schema_size: u32,
    column_offset: PosValue<i32>,
    num_columns: u32,
}

pub struct SimDataFile<R: Read + Seek> {
    reader: R,
    pub header: SimDataHeader,
    pub tables: Vec<TableInfo>,
    pub schemas: Vec<Schema>,

    schema_by_pos: HashMap<u64, usize>,
    pub string_table: Vec<String>,
    pub table_data: Vec<TableData>,
    row_data_pos: u64,
}

impl SimDataFile<BufReader<File>> {
    pub fn open<P: AsRef<Path>>(path: P, load_data: bool) -> Result<Self> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        Self::from_reader(reader, load_data, false)
    }
}

impl<R: Read + Seek> SimDataFile<R> {
    pub fn from_reader(mut reader: R, load_data: bool, jazz_mode: bool) -> Result<Self> {
        reader.seek(SeekFrom::Start(0))?;

        let mut magic = [0u8; 4];
        reader.read_exact(&mut magic)?;
        if &magic != b"DATA" {
            if &magic == b"<com" {
                return Err(SimDataError::XmlContent {
                    is_combined_xml: true,
                });
            }
            if jazz_mode {
                return Err(SimDataError::XmlContent {
                    is_combined_xml: false,
                });
            }
            return Err(SimDataError::InvalidMagic(magic));
        }

        reader.seek(SeekFrom::Start(0))?;
        let header = SimDataHeader::read_le(&mut reader)?;

        if !(256..=257).contains(&header.version) {
            return Err(SimDataError::UnsupportedVersion(header.version));
        }

        reader.seek(SeekFrom::Start(header.table_header_pos))?;
        let num_tables = header.num_tables.max(0) as usize;
        let mut tables = Vec::with_capacity(num_tables);
        for _ in 0..num_tables {
            tables.push(Self::read_table_info(&mut reader)?);
        }

        let row_data_pos = reader.stream_position()?;

        reader.seek(SeekFrom::Start(header.schema_pos))?;
        let num_schemas = header.num_schemas.max(0) as usize;
        let mut schemas = Vec::with_capacity(num_schemas);
        let mut schema_by_pos = HashMap::with_capacity(num_schemas);
        let mut last_column_end_pos = reader.stream_position()?;

        for idx in 0..num_schemas {
            let (schema, col_end) = Self::read_schema(&mut reader)?;
            last_column_end_pos = col_end;
            schema_by_pos.insert(schema.start_of_schema_pos, idx);
            schemas.push(schema);
        }

        let string_table = if load_data {
            Self::read_string_table(&mut reader, last_column_end_pos)?
        } else {
            Vec::new()
        };

        let mut sim_data = Self {
            reader,
            header,
            tables,
            schemas,
            schema_by_pos,
            string_table,
            table_data: Vec::new(),
            row_data_pos,
        };

        if load_data {
            sim_data.load_all_table_data()?;
        }

        Ok(sim_data)
    }

    /// Loads the data of all tables from the stream.
    pub fn load_all_table_data(&mut self) -> Result<()> {
        self.reader.seek(SeekFrom::Start(self.row_data_pos))?;
        let mut all_data = Vec::with_capacity(self.tables.len());
        for table_idx in 0..self.tables.len() {
            let data = self.read_table_data_sequential(table_idx)?;
            all_data.push(data);
        }
        self.table_data = all_data;
        Ok(())
    }

    /// Returns the current position of the internal reading stream.
    #[inline]
    pub fn stream_position(&mut self) -> Result<u64> {
        Ok(self.reader.stream_position()?)
    }

    #[inline]
    pub fn schema_for_table(&self, table_idx: usize) -> Result<Option<&Schema>> {
        let table = self
            .tables
            .get(table_idx)
            .ok_or(SimDataError::InvalidTableOrRow {
                table: table_idx,
                row: 0,
            })?;
        let Some(schema_pos) = table.schema_target_pos() else {
            return Ok(None);
        };
        let s_idx = *self
            .schema_by_pos
            .get(&schema_pos)
            .ok_or(SimDataError::SchemaNotFound(schema_pos))?;
        Ok(Some(&self.schemas[s_idx]))
    }

    #[inline]
    pub fn read_rel_offset_at(&mut self, offset: u64) -> Result<Option<u64>> {
        self.reader.seek(SeekFrom::Start(offset))?;
        let mut buf = [0u8; 4];
        self.reader.read_exact(&mut buf)?;
        let rel = i32::from_le_bytes(buf);
        Ok(resolve_rel_offset(offset, rel))
    }

    #[inline]
    pub fn read_exact_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<()> {
        self.reader.seek(SeekFrom::Start(offset))?;
        self.reader.read_exact(buf)?;
        Ok(())
    }

    /// Returns the cell value from the preloaded data
    #[inline]
    pub fn get_data(&self, table: usize, row: usize, col: usize) -> Option<&CellValue> {
        self.table_data.get(table)?.get(row)?.get(col)
    }

    pub fn read_row(&mut self, table_idx: usize, row_idx: usize) -> Result<Row> {
        let table = self
            .tables
            .get(table_idx)
            .ok_or(SimDataError::InvalidTableOrRow {
                table: table_idx,
                row: row_idx,
            })?;

        if row_idx >= table.row_count as usize {
            return Err(SimDataError::InvalidTableOrRow {
                table: table_idx,
                row: row_idx,
            });
        }

        let row_pos = table.aligned_row_data_offset + (row_idx as u64) * u64::from(table.row_size);
        self.read_row_in_table(table_idx, row_pos)
    }

    pub fn read_row_at(&mut self, row_pos: u64) -> Result<Row> {
        let table_idx = self.table_index_from_offset(row_pos)?;
        self.read_row_in_table(table_idx, row_pos)
    }

    pub fn table_index_from_offset(&self, offset: u64) -> Result<usize> {
        self.tables
            .iter()
            .position(|t| t.contains_offset(offset))
            .ok_or(SimDataError::TableNotFoundForOffset(offset))
    }

    pub fn resolve_string_ref(&mut self, start_pos: u64, data_offset: u32) -> Result<String> {
        let target = start_pos + u64::from(data_offset);
        Self::read_null_terminated_string_at(&mut self.reader, target)
    }

    pub fn read_null_terminated_bytes_at(&mut self, offset: u64) -> Result<Vec<u8>> {
        self.reader.seek(SeekFrom::Start(offset))?;
        let raw_str = NullString::read_le(&mut self.reader)?;
        Ok(raw_str.0)
    }

    pub fn into_inner(self) -> R {
        self.reader
    }

    fn read_row_in_table(&mut self, table_idx: usize, row_pos: u64) -> Result<Row> {
        self.reader.seek(SeekFrom::Start(row_pos))?;
        let table_type = self.tables[table_idx].data_type;
        let schema_target = self.tables[table_idx].schema_target_pos();

        if let Some(schema_pos) = schema_target {
            let s_idx = *self
                .schema_by_pos
                .get(&schema_pos)
                .ok_or(SimDataError::SchemaNotFound(schema_pos))?;

            let num_cols = self.schemas[s_idx].columns.len();
            let schema_size = u64::from(self.schemas[s_idx].schema_size);
            let mut values = Vec::with_capacity(num_cols);

            for col_idx in 0..num_cols {
                let col_offset = u64::from(self.schemas[s_idx].columns[col_idx].offset);
                let col_type = self.schemas[s_idx].columns[col_idx].data_type;

                self.reader.seek(SeekFrom::Start(row_pos + col_offset))?;
                values.push(Self::read_cell_value(&mut self.reader, col_type)?);
            }

            self.reader.seek(SeekFrom::Start(row_pos + schema_size))?;
            Ok(values)
        } else {
            let val = Self::read_cell_value(&mut self.reader, table_type)?;
            Ok(vec![val])
        }
    }

    fn read_table_info(reader: &mut R) -> Result<TableInfo> {
        let raw = RawTableInfo::read_le(reader)?;
        let table_end_pos = reader.stream_position()?;

        let start_of_schema_offset = raw.schema_offset.pos;
        let start_of_rows = raw
            .row_offset
            .pos
            .wrapping_add_signed(i64::from(raw.row_offset.val));
        let aligned_row_data_offset = (start_of_rows + 15) & !15;

        let name = match resolve_rel_offset(raw.name_offset.pos, raw.name_offset.val) {
            Some(target) => {
                let s = Self::read_null_terminated_string_at(reader, target)?;
                reader.seek(SeekFrom::Start(table_end_pos))?;
                s
            }
            None => String::from("Unnamed"),
        };

        Ok(TableInfo {
            name_offset: raw.name_offset.val,
            name_hash: raw.name_hash,
            schema_offset: raw.schema_offset.val,
            data_type: DataType::try_from(raw.data_type)?,
            row_size: raw.row_size,
            row_offset: raw.row_offset.val,
            row_count: raw.row_count,
            name,
            start_of_schema_offset,
            start_of_rows,
            aligned_row_data_offset,
        })
    }

    fn read_schema(reader: &mut R) -> Result<(Schema, u64)> {
        let raw = RawSchema::read_le(reader)?;
        let schema_end_pos = reader.stream_position()?;

        let columns_start = raw
            .column_offset
            .pos
            .wrapping_add_signed(i64::from(raw.column_offset.val));
        reader.seek(SeekFrom::Start(columns_start))?;

        let num_cols = raw.num_columns as usize;
        let mut columns = Vec::with_capacity(num_cols);
        for _ in 0..num_cols {
            columns.push(Self::read_schema_column(reader)?);
        }
        let last_column_end_pos = reader.stream_position()?;

        let name = match resolve_rel_offset(raw.name_offset.pos, raw.name_offset.val) {
            Some(target) => Self::read_null_terminated_string_at(reader, target)?,
            None => String::from("Unnamed"),
        };

        reader.seek(SeekFrom::Start(schema_end_pos))?;

        Ok((
            Schema {
                name_offset: raw.name_offset.val,
                name_hash: raw.name_hash,
                schema_hash: raw.schema_hash,
                schema_size: raw.schema_size,
                column_offset: raw.column_offset.val,
                columns,
                name,
                start_of_schema_pos: raw.name_offset.pos,
            },
            last_column_end_pos,
        ))
    }

    fn read_schema_column(reader: &mut R) -> Result<SchemaColumn> {
        let raw = RawSchemaColumn::read_le(reader)?;
        let col_end_pos = reader.stream_position()?;

        let name = match resolve_rel_offset(raw.name_offset.pos, raw.name_offset.val) {
            Some(target) => {
                let s = Self::read_null_terminated_string_at(reader, target)?;
                reader.seek(SeekFrom::Start(col_end_pos))?;
                s
            }
            None => String::from("Unnamed"),
        };

        Ok(SchemaColumn {
            name_offset: raw.name_offset.val,
            name_hash: raw.name_hash,
            data_type: raw.data_type,
            flags: raw.flags,
            offset: raw.offset,
            schema_offset: raw.schema_offset,
            name,
        })
    }

    fn read_string_table(reader: &mut R, start_pos: u64) -> Result<Vec<String>> {
        let end_pos = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(start_pos))?;

        let mut strings = Vec::new();
        let mut cur_offset = start_pos;
        while cur_offset < end_pos {
            let raw_str = NullString::read_le(reader)?;
            let byte_len = (raw_str.0.len() as u64) + 1;
            let s = String::from_utf8(raw_str.0).map_err(|source| SimDataError::InvalidUtf8 {
                offset: cur_offset,
                source,
            })?;
            strings.push(s);
            cur_offset += byte_len;
        }

        Ok(strings)
    }

    fn read_null_terminated_string_at(reader: &mut R, offset: u64) -> Result<String> {
        reader.seek(SeekFrom::Start(offset))?;
        let raw_str = NullString::read_le(reader)?;
        String::from_utf8(raw_str.0).map_err(|source| SimDataError::InvalidUtf8 { offset, source })
    }

    fn seek_to_alignment(reader: &mut R, alignment_mask: u64) -> Result<()> {
        let cur_pos = reader.stream_position()?;
        let pad = (cur_pos.wrapping_neg()) & alignment_mask;
        if pad > 0 {
            reader.seek(SeekFrom::Current(pad as i64))?;
        }
        Ok(())
    }

    fn read_table_data_sequential(&mut self, table_idx: usize) -> Result<TableData> {
        Self::seek_to_alignment(&mut self.reader, 15)?;

        let row_count = self.tables[table_idx].row_count as usize;
        let table_data_type = self.tables[table_idx].data_type;
        let schema_target_pos = self.tables[table_idx].schema_target_pos();

        let mut rows = Vec::with_capacity(row_count);
        let mut alignment: u64 = 1;

        let schema_idx = match schema_target_pos {
            Some(pos) => Some(
                *self
                    .schema_by_pos
                    .get(&pos)
                    .ok_or(SimDataError::SchemaNotFound(pos))?,
            ),
            None => None,
        };

        for _ in 0..row_count {
            if let Some(s_idx) = schema_idx {
                let row_start = self.reader.stream_position()?;
                let num_cols = self.schemas[s_idx].columns.len();
                let schema_size = u64::from(self.schemas[s_idx].schema_size);
                let mut row_values = Vec::with_capacity(num_cols);

                for col_idx in 0..num_cols {
                    let col_offset = u64::from(self.schemas[s_idx].columns[col_idx].offset);
                    let col_type = self.schemas[s_idx].columns[col_idx].data_type;

                    self.reader.seek(SeekFrom::Start(row_start + col_offset))?;
                    let val = Self::read_cell_value(&mut self.reader, col_type)?;
                    row_values.push(val);

                    let col_align = col_type.alignment();
                    if col_align > alignment {
                        alignment = col_align;
                    }
                }

                self.reader.seek(SeekFrom::Start(row_start + schema_size))?;
                rows.push(row_values);
            } else {
                let val = Self::read_cell_value(&mut self.reader, table_data_type)?;
                alignment = table_data_type.alignment();
                rows.push(vec![val]);
            }

            Self::seek_to_alignment(&mut self.reader, alignment - 1)?;
        }

        Self::seek_to_alignment(&mut self.reader, 15)?;
        Ok(rows)
    }

    fn read_cell_value(reader: &mut R, data_type: DataType) -> Result<CellValue> {
        let value = match data_type {
            DataType::Bool => CellValue::Bool(u8::read_le(reader)? != 0),
            DataType::Char8 => CellValue::Char8(char::from(u8::read_le(reader)?)),
            DataType::UInt8 => CellValue::UInt8(u8::read_le(reader)?),
            DataType::Int8 => CellValue::Int8(i8::read_le(reader)?),
            DataType::Int16 => CellValue::Int16(i16::read_le(reader)?),
            DataType::UInt16 => CellValue::UInt16(u16::read_le(reader)?),
            DataType::Int32 => CellValue::Int32(i32::read_le(reader)?),
            DataType::UInt32 => CellValue::UInt32(u32::read_le(reader)?),
            DataType::Int64 => CellValue::Int64(i64::read_le(reader)?),
            DataType::UInt64 => CellValue::UInt64(u64::read_le(reader)?),
            DataType::Float => CellValue::Float(f32::read_le(reader)?),
            DataType::String8 => CellValue::String8(StringRef::read_le(reader)?),
            DataType::HashedString8 => CellValue::HashedString8(HashedStringRef::read_le(reader)?),
            DataType::Object => CellValue::Object(ObjectRef::read_le(reader)?),
            DataType::Vector => CellValue::Vector(VectorRef::read_le(reader)?),
            DataType::Float2 => CellValue::Float2(Vector2::read_le(reader)?),
            DataType::Float3 => CellValue::Float3(Vector3::read_le(reader)?),
            DataType::Float4 => CellValue::Float4(Vector4::read_le(reader)?),
            DataType::TableSetReference => CellValue::TableSetReference(u64::read_le(reader)?),
            DataType::ResourceKey => CellValue::ResourceKey(ResourceKey::read_le(reader)?),
            DataType::LocKey => CellValue::LocKey(u32::read_le(reader)?),
            DataType::Undefined => CellValue::Undefined,
        };
        Ok(value)
    }
}
