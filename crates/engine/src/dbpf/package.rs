use crate::dbpf::resource::{CompressionType, IndexContext, Resource, ResourceStream};
use crate::errors::dbpf::{DbpfError, Result};
use binrw::{binread, BinRead};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Safety limit on DBPF index buffer allocation (64 MiB).
const MAX_INDEX_BYTES: usize = 64 * 1024 * 1024;

#[binread]
#[br(little, magic = b"DBPF")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DbpfHeader {
    pub major_version: u32,
    pub minor_version: u32,

    #[br(pad_before = 24)]
    pub record_count: u32,

    pub index_position_low: u32,
    pub record_size: u32,

    #[br(pad_before = 16)]
    pub index_position_high: u64,
}

impl DbpfHeader {
    #[inline]
    pub const fn index_offset(&self) -> u64 {
        if self.index_position_high != 0 {
            self.index_position_high
        } else {
            self.index_position_low as u64
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResourceFilter {
    pub resource_type: Option<u32>,
    pub group: Option<u32>,
    pub instance: Option<u64>,
}

impl ResourceFilter {
    pub const fn new() -> Self {
        Self {
            resource_type: None,
            group: None,
            instance: None,
        }
    }

    pub const fn with_type(mut self, resource_type: u32) -> Self {
        self.resource_type = Some(resource_type);
        self
    }

    pub const fn with_group(mut self, group: u32) -> Self {
        self.group = Some(group);
        self
    }

    pub const fn with_instance(mut self, instance: u64) -> Self {
        self.instance = Some(instance);
        self
    }

    #[inline]
    pub fn matches(&self, resource: &Resource) -> bool {
        self.resource_type.is_none_or(|t| resource.resource_type == t)
            && self.group.is_none_or(|g| resource.group == g)
            && self.instance.is_none_or(|i| resource.instance == i)
    }
}

#[inline]
fn read_u32_le(buf: &[u8], pos: &mut usize) -> std::io::Result<u32> {
    let bytes: [u8; 4] = buf
        .get(*pos..*pos + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "Unexpected end of DBPF index buffer (u32)",
            )
        })?;
    *pos += 4;
    Ok(u32::from_le_bytes(bytes))
}

#[inline]
fn read_u16_le(buf: &[u8], pos: &mut usize) -> std::io::Result<u16> {
    let bytes: [u8; 2] = buf
        .get(*pos..*pos + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "Unexpected end of DBPF index buffer (u16)",
            )
        })?;
    *pos += 2;
    Ok(u16::from_le_bytes(bytes))
}

pub struct Package<R: Read + Seek> {
    reader: R,
    path: Option<PathBuf>,
    pub header: DbpfHeader,
    pub index_context: IndexContext,
    resources: Vec<Resource>,
}

impl Package<BufReader<File>> {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path_buf = path.as_ref().to_path_buf();
        let file = File::open(&path_buf)?;
        let reader = BufReader::with_capacity(64 * 1024, file);

        let mut pkg = Self::from_reader(reader)?;
        pkg.path = Some(path_buf);

        Ok(pkg)
    }
}

impl<R: Read + Seek> Package<R> {
    pub fn from_reader(mut reader: R) -> Result<Self> {
        reader.seek(SeekFrom::Start(0))?;
        let header = DbpfHeader::read_le(&mut reader)?;

        if header.major_version != 2 || header.minor_version != 1 {
            return Err(DbpfError::UnsupportedVersion {
                major: header.major_version,
                minor: header.minor_version,
            });
        }

        let count = header.record_count as usize;
        reader.seek(SeekFrom::Start(header.index_offset()))?;

        // Read the index block into an in-memory buffer, capped to guard against malformed headers
        let raw_index_len = if header.record_size > 0 {
            header.record_size as usize
        } else {
            4usize.saturating_add(count.saturating_mul(32))
        };
        let index_byte_len = raw_index_len.min(MAX_INDEX_BYTES);
        let mut index_buf = Vec::with_capacity(index_byte_len);
        reader
            .by_ref()
            .take(index_byte_len as u64)
            .read_to_end(&mut index_buf)?;
        let buf = &index_buf[..];
        let mut pos = 0usize;

        let flags = if count > 0 || buf.len() >= 4 {
            read_u32_le(buf, &mut pos)?
        } else {
            0
        };
        let const_type = if (flags & 0x01) != 0 {
            Some(read_u32_le(buf, &mut pos)?)
        } else {
            None
        };
        let const_group = if (flags & 0x02) != 0 {
            Some(read_u32_le(buf, &mut pos)?)
        } else {
            None
        };
        let const_instance_ex = if (flags & 0x04) != 0 {
            Some(read_u32_le(buf, &mut pos)?)
        } else {
            None
        };
        let index_context = IndexContext::new(const_type, const_group, const_instance_ex);

        let mut resources = Vec::with_capacity(count.min(buf.len() / 20));
        for _ in 0..count {
            let resource_type = match const_type {
                Some(v) => v,
                None => read_u32_le(buf, &mut pos)?,
            };
            let group = match const_group {
                Some(v) => v,
                None => read_u32_le(buf, &mut pos)?,
            };
            let instance_ex = match const_instance_ex {
                Some(v) => v,
                None => read_u32_le(buf, &mut pos)?,
            };
            let instance_lo = read_u32_le(buf, &mut pos)?;
            let instance = (u64::from(instance_ex) << 32) | u64::from(instance_lo);
            let position = read_u32_le(buf, &mut pos)?;
            let raw_size = read_u32_le(buf, &mut pos)?;
            let extended_compression = (raw_size & 0x8000_0000) != 0;
            let compressed_size = raw_size & 0x7FFF_FFFF;
            let decompressed_size = read_u32_le(buf, &mut pos)?;

            let (compression_type, commited) = if extended_compression {
                let raw_comp = read_u16_le(buf, &mut pos)?;
                let comm = read_u16_le(buf, &mut pos)?;
                (CompressionType::from(raw_comp), comm)
            } else {
                (CompressionType::Uncompressed, 0)
            };

            resources.push(Resource {
                resource_type,
                group,
                instance,
                position,
                extended_compression,
                compressed_size,
                decompressed_size,
                compression_type,
                commited,
            });
        }

        Ok(Self {
            reader,
            path: None,
            header,
            index_context,
            resources,
        })
    }

    #[inline]
    pub fn name(&self) -> Option<&OsStr> {
        self.path.as_deref()?.file_name()
    }

    #[inline]
    pub fn folder(&self) -> Option<&Path> {
        self.path.as_deref()?.parent()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.resources.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.resources.is_empty()
    }

    #[inline]
    pub fn resources(&self) -> &[Resource] {
        &self.resources
    }

    #[inline]
    pub fn resource(&self, idx: usize) -> Option<&Resource> {
        self.resources.get(idx)
    }

    pub fn search_resources(&self, filter: ResourceFilter) -> impl Iterator<Item = &Resource> + '_ {
        self.resources
            .iter()
            .filter(move |entry| !entry.is_deleted() && filter.matches(entry))
    }

    pub fn get_resource_item(&self, filter: ResourceFilter) -> Option<&Resource> {
        self.search_resources(filter).next()
    }

    pub fn open_resource_stream(
        &mut self,
        resource: &Resource,
        decompress: bool,
    ) -> Result<ResourceStream<'_, R>> {
        resource.open_stream(&mut self.reader, decompress)
    }

    pub fn open_resource_stream_by_filter(
        &mut self,
        filter: ResourceFilter,
        decompress: bool,
    ) -> Result<ResourceStream<'_, R>> {
        let resource = *self
            .get_resource_item(filter)
            .ok_or(DbpfError::ResourceNotFound)?;

        resource.open_stream(&mut self.reader, decompress)
    }

    pub fn get_resource_data(&mut self, resource: &Resource) -> Result<Vec<u8>> {
        resource.read_data(&mut self.reader, true)
    }

    pub fn get_resource_data_by_filter(&mut self, filter: ResourceFilter) -> Result<Vec<u8>> {
        let resource = *self
            .get_resource_item(filter)
            .ok_or(DbpfError::ResourceNotFound)?;

        resource.read_data(&mut self.reader, true)
    }

    pub fn into_inner(self) -> R {
        self.reader
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::{Cursor, Read, Write};

    #[test]
    fn test_package_streaming_read_and_search() {
        let payload = b"Streaming resource payload inside DBPF 2.1 package";
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(payload).unwrap();
        let compressed_payload = encoder.finish().unwrap();

        let data_offset = 96u32;
        let index_offset = data_offset + (compressed_payload.len() as u32);

        let mut buf = Vec::new();
        buf.extend_from_slice(b"DBPF");
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&[0u8; 24]);
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&36u32.to_le_bytes());
        buf.extend_from_slice(&[0u8; 16]);
        buf.extend_from_slice(&(index_offset as u64).to_le_bytes());
        buf.extend_from_slice(&[0u8; 24]);

        buf.extend_from_slice(&compressed_payload);

        buf.extend_from_slice(&0x01u32.to_le_bytes());
        buf.extend_from_slice(&0x545A_C67Au32.to_le_bytes());

        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0x0000_0001u32.to_le_bytes());
        buf.extend_from_slice(&0x0000_0002u32.to_le_bytes());
        buf.extend_from_slice(&data_offset.to_le_bytes());
        buf.extend_from_slice(&((compressed_payload.len() as u32) | 0x8000_0000).to_le_bytes());
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(&0x5A42u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());

        let mut pkg = Package::from_reader(Cursor::new(buf)).unwrap();
        assert_eq!(pkg.len(), 1);

        let filter = ResourceFilter::new()
            .with_type(0x545A_C67A)
            .with_group(0)
            .with_instance(0x0000_0001_0000_0002);

        let matches: Vec<_> = pkg.search_resources(filter).collect();
        assert_eq!(matches.len(), 1);

        let mut stream = pkg.open_resource_stream_by_filter(filter, true).unwrap();
        let mut out = Vec::new();
        stream.read_to_end(&mut out).unwrap();
        assert_eq!(out, payload);
    }
}
