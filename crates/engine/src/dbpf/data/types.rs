use crate::dbpf::data::utils::resolve_rel_offset;
use crate::errors::sim_data::Result;
use crate::errors::sim_data::SimDataError;
use binrw::{PosValue, binread};

#[binread]
#[br(little, repr = u16)]
#[repr(u16)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum DataType {
    Bool = 0,
    Char8 = 1,
    Int8 = 2,
    UInt8 = 3,
    Int16 = 4,
    UInt16 = 5,
    Int32 = 6,
    UInt32 = 7,
    Int64 = 8,
    UInt64 = 9,
    Float = 10,
    String8 = 11,
    HashedString8 = 12,
    Object = 13,
    Vector = 14,
    Float2 = 15,
    Float3 = 16,
    Float4 = 17,
    TableSetReference = 18,
    ResourceKey = 19,
    LocKey = 20,
    Undefined = 21,
}

impl TryFrom<u32> for DataType {
    type Error = SimDataError;

    #[inline]
    fn try_from(value: u32) -> Result<Self> {
        match value {
            0 => Ok(Self::Bool),
            1 => Ok(Self::Char8),
            2 => Ok(Self::Int8),
            3 => Ok(Self::UInt8),
            4 => Ok(Self::Int16),
            5 => Ok(Self::UInt16),
            6 => Ok(Self::Int32),
            7 => Ok(Self::UInt32),
            8 => Ok(Self::Int64),
            9 => Ok(Self::UInt64),
            10 => Ok(Self::Float),
            11 => Ok(Self::String8),
            12 => Ok(Self::HashedString8),
            13 => Ok(Self::Object),
            14 => Ok(Self::Vector),
            15 => Ok(Self::Float2),
            16 => Ok(Self::Float3),
            17 => Ok(Self::Float4),
            18 => Ok(Self::TableSetReference),
            19 => Ok(Self::ResourceKey),
            20 => Ok(Self::LocKey),
            21 => Ok(Self::Undefined),
            _ => Err(SimDataError::InvalidDataType(value)),
        }
    }
}

impl DataType {
    #[inline]
    pub const fn alignment(self) -> u64 {
        match self {
            Self::Bool | Self::Char8 | Self::Int8 | Self::UInt8 | Self::Undefined => 1,
            Self::Int16 | Self::UInt16 => 2,
            Self::Int32
            | Self::UInt32
            | Self::Float
            | Self::String8
            | Self::HashedString8
            | Self::Object
            | Self::Vector
            | Self::Float2
            | Self::Float3
            | Self::Float4
            | Self::LocKey => 4,
            Self::Int64 | Self::UInt64 | Self::TableSetReference | Self::ResourceKey => 8,
        }
    }
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Vector2 {
    pub x: f32,
    pub y: f32,
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Vector4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct StringRef {
    #[br(temp)]
    raw_offset: PosValue<u32>,

    #[br(calc = raw_offset.val)]
    pub data_offset: u32,

    #[br(calc = raw_offset.pos)]
    pub start_of_data_offset: u64,
}

impl StringRef {
    /// Calculates the target offset with the interpretation of `data_offset` as a signed `i32`.
    #[inline]
    pub const fn target_offset(&self) -> Option<u64> {
        resolve_rel_offset(self.start_of_data_offset, self.data_offset as i32)
    }
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct HashedStringRef {
    #[br(temp)]
    raw_offset: PosValue<u32>,

    #[br(calc = raw_offset.val)]
    pub data_offset: u32,

    pub hash: u32,

    #[br(calc = raw_offset.pos)]
    pub start_of_data_offset: u64,
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ObjectRef {
    #[br(temp)]
    raw_offset: PosValue<u32>,

    #[br(calc = raw_offset.val)]
    pub data_offset: u32,

    #[br(calc = raw_offset.pos)]
    pub start_of_data_offset: u64,
}

impl ObjectRef {
    /// Returns a signed offset
    #[inline]
    pub const fn signed_offset(&self) -> i32 {
        self.data_offset as i32
    }

    /// Returns the target position in the stream if the offset is not equal to `RELOFFSET_NULL`
    #[inline]
    pub const fn target_offset(&self) -> Option<u64> {
        resolve_rel_offset(self.start_of_data_offset, self.data_offset as i32)
    }
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct VectorRef {
    #[br(temp)]
    raw_offset: PosValue<u32>,

    #[br(calc = raw_offset.val)]
    pub data_offset: u32,

    pub count: u32,

    #[br(calc = raw_offset.pos)]
    pub start_of_data_offset: u64,
}

#[binread]
#[br(little)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct ResourceKey {
    pub instance: u64,
    pub resource_type: u32,
    pub group: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    Bool(bool),
    Char8(char),
    Int8(i8),
    UInt8(u8),
    Int16(i16),
    UInt16(u16),
    Int32(i32),
    UInt32(u32),
    Int64(i64),
    UInt64(u64),
    Float(f32),
    String8(StringRef),
    HashedString8(HashedStringRef),
    Object(ObjectRef),
    Vector(VectorRef),
    Float2(Vector2),
    Float3(Vector3),
    Float4(Vector4),
    TableSetReference(u64),
    ResourceKey(ResourceKey),
    LocKey(u32),
    Undefined,
}

impl CellValue {
    /// Extracts the `u32` (or non-negative `i32`) used for row indexes in `BinaryTuning`.
    #[inline]
    pub fn as_index(&self) -> Result<usize> {
        match *self {
            Self::UInt32(v) => Ok(v as usize),
            Self::Int32(v) if v >= 0 => Ok(v as usize),
            Self::UInt16(v) => Ok(v as usize),
            Self::Int16(v) if v >= 0 => Ok(v as usize),
            _ => Err(SimDataError::UnexpectedCellType {
                expected: "integer index (UInt32 / Int32)",
            }),
        }
    }

    /// Retrieves an `ObjectRef` reference (or an equivalent `StringRef` with an offset and a base position).
    #[inline]
    pub fn as_object_ref(&self) -> Result<ObjectRef> {
        match *self {
            Self::Object(obj) => Ok(obj),
            Self::String8(s) => Ok(ObjectRef {
                data_offset: s.data_offset,
                start_of_data_offset: s.start_of_data_offset,
            }),
            _ => Err(SimDataError::UnexpectedCellType {
                expected: "ObjectRef / StringRef",
            }),
        }
    }

    /// Retrieves the `VectorRef`
    #[inline]
    pub fn as_vector_ref(&self) -> Result<VectorRef> {
        match *self {
            Self::Vector(vec_ref) => Ok(vec_ref),
            _ => Err(SimDataError::UnexpectedCellType {
                expected: "VectorRef",
            }),
        }
    }
}

#[binread]
#[br(little)]
#[derive(Debug, Clone)]
pub struct SimDataHeader {
    pub magic: [u8; 4],
    pub version: u32,

    #[br(temp)]
    raw_table_offset: PosValue<i32>,

    #[br(calc = raw_table_offset.val)]
    pub table_header_offset: i32,

    #[br(calc = raw_table_offset.pos.wrapping_add_signed(i64::from(raw_table_offset.val)))]
    pub table_header_pos: u64,

    pub num_tables: i32,

    #[br(temp)]
    raw_schema_offset: PosValue<i32>,

    #[br(calc = raw_schema_offset.val)]
    pub schema_offset: i32,

    #[br(calc = raw_schema_offset.pos.wrapping_add_signed(i64::from(raw_schema_offset.val)))]
    pub schema_pos: u64,

    pub num_schemas: i32,

    #[br(if(version >= 0x0101))]
    pub unused: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct TableInfo {
    pub name_offset: i32,
    pub name_hash: u32,
    pub schema_offset: i32,
    pub data_type: DataType,
    pub row_size: u32,
    pub row_offset: i32,
    pub row_count: u32,
    pub name: String,
    pub start_of_schema_offset: u64,
    pub start_of_rows: u64,

    pub aligned_row_data_offset: u64,
}

impl TableInfo {
    /// The absolute position of the schema in the file, if the schema is specified for the table.
    #[inline]
    pub const fn schema_target_pos(&self) -> Option<u64> {
        resolve_rel_offset(self.start_of_schema_offset, self.schema_offset)
    }

    /// Checks whether the byte offset `offset` falls within the row range of this table.
    #[inline]
    pub const fn contains_offset(&self, offset: u64) -> bool {
        let total_bytes = (self.row_size as u64) * (self.row_count as u64);
        offset >= self.aligned_row_data_offset
            && offset < self.aligned_row_data_offset + total_bytes
    }
}

#[derive(Debug, Clone)]
pub struct SchemaColumn {
    pub name_offset: i32,
    pub name_hash: u32,
    pub data_type: DataType,
    pub flags: u16,
    pub offset: u32,
    pub schema_offset: i32,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Schema {
    pub name_offset: i32,
    pub name_hash: u32,
    pub schema_hash: u32,
    pub schema_size: u32,
    pub column_offset: i32,
    pub columns: Vec<SchemaColumn>,
    pub name: String,
    pub start_of_schema_pos: u64,
}

pub type Row = Vec<CellValue>;
pub type TableData = Vec<Row>;
