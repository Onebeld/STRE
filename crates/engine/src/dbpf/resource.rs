use std::io;
use std::io::{Read, Seek, SeekFrom};
use flate2::read::DeflateDecoder;
use crate::errors::dbpf::{DbpfError, Result};

/// Combined Tuning resource type (`0x62E94D38`).
pub const COMBINED_TUNING_TYPE: u32 = 0x62E9_4D38;

/// Animation and state-machine `JAZZ` resource type (`0x02D5DF13`).
pub const JAZZ_RESOURCE_TYPE: u32 = 0x02D5_DF13;

/// Module Tuning (`<M>`) resource type (`0x03B33DDF`).
pub const MODULE_TUNING_TYPE: u32 = 0x03B3_3DDF;

/// Maximum allowed decompressed payload size (256 MiB) to guard against corrupted headers.
const MAX_DECOMPRESSED_SIZE: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionType {
    Uncompressed,
    Zlib,
    Internal,
    Deleted,
    Unknown(u16),
}

impl From<u16> for CompressionType {
    fn from(code: u16) -> Self {
        match code {
            0x0000 => Self::Uncompressed,
            0x5A42 => Self::Zlib,
            0xFFFF | 0xFFFE => Self::Internal,
            0xFFE0 => Self::Deleted,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndexContext {
    pub const_type: Option<u32>,
    pub const_group: Option<u32>,
    pub const_instance_ex: Option<u32>,
}

impl IndexContext {
    #[must_use]
    pub const fn new(
        const_type: Option<u32>,
        const_group: Option<u32>,
        const_instance_ex: Option<u32>,
    ) -> Self {
        Self {
            const_type,
            const_group,
            const_instance_ex,
        }
    }
}

pub enum ResourceStream<'a, R: Read> {
    Raw(io::Take<&'a mut R>),
    Zlib(DeflateDecoder<io::Take<&'a mut R>>),
    Buffered(io::Cursor<Vec<u8>>),
}

impl<R: Read> Read for ResourceStream<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Raw(r) => r.read(buf),
            Self::Zlib(z) => z.read(buf),
            Self::Buffered(c) => c.read(buf),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resource {
    /// Resource type
    pub resource_type: u32,
    /// Resource group
    pub group: u32,
    pub instance: u64,
    pub position: u32,
    pub extended_compression: bool,
    pub compressed_size: u32,
    pub decompressed_size: u32,
    pub compression_type: CompressionType,
    pub commited: u16,
}

impl Resource {
    #[inline]
    pub const fn is_deleted(&self) -> bool {
        self.extended_compression && matches!(self.compression_type, CompressionType::Deleted)
    }

    pub fn open_stream<'a, R: Read + Seek>(
        &self,
        reader: &'a mut R,
        decompress: bool,
    ) -> Result<ResourceStream<'a, R>> {
        if self.is_deleted() {
            return Err(DbpfError::DeletedResource);
        }

        reader.seek(SeekFrom::Start(u64::from(self.position)))?;
        let mut limited = reader.take(u64::from(self.compressed_size));

        if !decompress || !self.extended_compression {
            return Ok(ResourceStream::Raw(limited));
        }

        match self.compression_type {
            CompressionType::Uncompressed => Ok(ResourceStream::Raw(limited)),
            CompressionType::Zlib => {
                let mut zlib_header = [0u8; 2];
                limited.read_exact(&mut zlib_header)?;
                Ok(ResourceStream::Zlib(DeflateDecoder::new(limited)))
            }
            CompressionType::Internal => {
                let mut compressed = Vec::with_capacity((self.compressed_size as usize).min(MAX_DECOMPRESSED_SIZE));
                limited.read_to_end(&mut compressed)?;
                let decompressed = decompress_refpack_slice(&compressed, self.decompressed_size as usize)?;
                Ok(ResourceStream::Buffered(io::Cursor::new(decompressed)))
            }
            CompressionType::Deleted => Err(DbpfError::DeletedResource),
            CompressionType::Unknown(code) => Err(DbpfError::UnknownCompression(code)),
        }
    }

    pub fn read_data<R: Read + Seek>(&self, reader: &mut R, decompress: bool) -> Result<Vec<u8>> {
        let raw_cap = if decompress && self.extended_compression {
            self.decompressed_size as usize
        } else {
            self.compressed_size as usize
        };
        let capacity = raw_cap.min(MAX_DECOMPRESSED_SIZE);

        let mut stream = self.open_stream(reader, decompress)?;
        if let ResourceStream::Buffered(cursor) = stream {
            return Ok(cursor.into_inner());
        }

        let mut output = Vec::with_capacity(capacity);
        stream.read_to_end(&mut output)?;
        Ok(output)
    }

    /// Decompresses raw in-memory resource bytes according to this resource's compression settings.
    pub fn decompress_data(&self, raw: &[u8]) -> Result<Vec<u8>> {
        if self.is_deleted() {
            return Err(DbpfError::DeletedResource);
        }
        if !self.extended_compression {
            return Ok(raw.to_vec());
        }

        match self.compression_type {
            CompressionType::Uncompressed => Ok(raw.to_vec()),
            CompressionType::Zlib => {
                if raw.len() < 2 {
                    return Err(DbpfError::InvalidRefPack(
                        "Compressed zlib payload is shorter than 2-byte header",
                    ));
                }
                let mut decoder = DeflateDecoder::new(&raw[2..]);
                let cap = (self.decompressed_size as usize).min(MAX_DECOMPRESSED_SIZE);
                let mut output = Vec::with_capacity(cap);
                decoder.read_to_end(&mut output)?;
                Ok(output)
            }
            CompressionType::Internal => {
                decompress_refpack_slice(raw, self.decompressed_size as usize)
            }
            CompressionType::Deleted => Err(DbpfError::DeletedResource),
            CompressionType::Unknown(code) => Err(DbpfError::UnknownCompression(code)),
        }
    }

    pub fn copy_to<R: Read + Seek, W: io::Write>(
        &self,
        reader: &mut R,
        writer: &mut W,
        decompress: bool,
    ) -> Result<u64> {
        let mut stream = self.open_stream(reader, decompress)?;
        let written = io::copy(&mut stream, writer)?;
        Ok(written)
    }
}

pub fn decompress_refpack<R: Read>(mut reader: R, decompressed_size: usize) -> Result<Vec<u8>> {
    if decompressed_size == 0 {
        return Ok(Vec::new());
    }
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf)?;
    decompress_refpack_slice(&buf, decompressed_size)
}

fn decompress_refpack_slice(data: &[u8], decompressed_size: usize) -> Result<Vec<u8>> {
    if decompressed_size == 0 {
        return Ok(Vec::new());
    }
    if decompressed_size > MAX_DECOMPRESSED_SIZE {
        return Err(DbpfError::InvalidRefPack(
            "Declared decompressed RefPack size exceeds safety limit",
        ));
    }
    if data.len() < 2 {
        return Err(DbpfError::InvalidRefPack("RefPack header is truncated"));
    }

    let size_field_len = if (data[0] & 0x80) != 0 { 4 } else { 3 };
    let mut pos = 2 + size_field_len;
    if pos > data.len() {
        return Err(DbpfError::InvalidRefPack("RefPack size header is truncated"));
    }

    let mut udata = Vec::with_capacity(decompressed_size);

    while pos < data.len() {
        let control = data[pos];
        pos += 1;

        match control {
            0x00..=0x7F => {
                let &b0 = data
                    .get(pos)
                    .ok_or(DbpfError::InvalidRefPack("Unexpected EOF in 2-byte command"))?;
                pos += 1;
                let literal_len = (control & 0x03) as usize;
                let copy_len = (((control & 0x1C) >> 2) as usize) + 3;
                let copy_offset = (((control as usize) & 0x60) << 3) | (b0 as usize);

                copy_literals_slice(data, &mut pos, &mut udata, literal_len)?;
                copy_backref(&mut udata, copy_offset, copy_len)?;
            }
            0x80..=0xBF => {
                let extra = data
                    .get(pos..pos + 2)
                    .ok_or(DbpfError::InvalidRefPack("Unexpected EOF in 3-byte command"))?;
                pos += 2;
                let literal_len = (extra[0] >> 6) as usize;
                let copy_len = ((control & 0x3F) as usize) + 4;
                let copy_offset = (((extra[0] as usize) & 0x3F) << 8) | (extra[1] as usize);

                copy_literals_slice(data, &mut pos, &mut udata, literal_len)?;
                copy_backref(&mut udata, copy_offset, copy_len)?;
            }
            0xC0..=0xDF => {
                let extra = data
                    .get(pos..pos + 3)
                    .ok_or(DbpfError::InvalidRefPack("Unexpected EOF in 4-byte command"))?;
                pos += 3;
                let literal_len = (control & 0x03) as usize;
                let copy_len = (((control as usize) & 0x0C) << 6) + (extra[2] as usize) + 5;
                let copy_offset = (((control as usize) & 0x10) << 12)
                    | ((extra[0] as usize) << 8)
                    | (extra[1] as usize);

                copy_literals_slice(data, &mut pos, &mut udata, literal_len)?;
                copy_backref(&mut udata, copy_offset, copy_len)?;
            }
            0xE0..=0xFB => {
                let literal_len = (((control & 0x1F) as usize) << 2) + 4;
                copy_literals_slice(data, &mut pos, &mut udata, literal_len)?;
            }
            0xFC..=0xFF => {
                let literal_len = (control & 0x03) as usize;
                if literal_len > 0 {
                    copy_literals_slice(data, &mut pos, &mut udata, literal_len)?;
                }
                break;
            }
        }
    }

    Ok(udata)
}

#[inline]
fn copy_literals_slice(
    data: &[u8],
    pos: &mut usize,
    udata: &mut Vec<u8>,
    len: usize,
) -> Result<()> {
    if len == 0 {
        return Ok(());
    }
    let slice = data
        .get(*pos..*pos + len)
        .ok_or(DbpfError::InvalidRefPack("Literal run extends past end of input"))?;
    *pos += len;
    udata.extend_from_slice(slice);
    Ok(())
}

#[inline]
fn copy_backref(udata: &mut Vec<u8>, copy_offset: usize, copy_len: usize) -> Result<()> {
    let distance = copy_offset + 1;
    if distance > udata.len() {
        return Err(DbpfError::InvalidRefPack(
            "The offset of the back reference is beyond the unpacked buffer.",
        ));
    }

    let start = udata.len() - distance;
    if distance >= copy_len {
        udata.extend_from_within(start..start + copy_len);
    } else if distance == 1 {
        let repeated = udata[start];
        udata.resize(udata.len() + copy_len, repeated);
    } else {
        udata.reserve(copy_len);
        let mut remaining = copy_len;
        while remaining > 0 {
            let chunk = remaining.min(udata.len() - start);
            udata.extend_from_within(start..start + chunk);
            remaining -= chunk;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_copy_backref_distance_ge_len() {
        let mut buf = vec![1, 2, 3, 4, 5];
        // copy_offset 3 => distance 4 (start = 5 - 4 = 1), copy_len 3
        copy_backref(&mut buf, 3, 3).unwrap();
        assert_eq!(buf, vec![1, 2, 3, 4, 5, 2, 3, 4]);
    }

    #[test]
    fn test_copy_backref_distance_one() {
        let mut buf = vec![1, 2, 3];
        // copy_offset 0 => distance 1 (start = 3 - 1 = 2, val = 3), copy_len 4
        copy_backref(&mut buf, 0, 4).unwrap();
        assert_eq!(buf, vec![1, 2, 3, 3, 3, 3, 3]);
    }

    #[test]
    fn test_copy_backref_overlapping() {
        // distance 3, copy_len 8 (exceeds distance multiple times)
        let mut buf = vec![10, 20, 30];
        // copy_offset 2 => distance 3. Repeating pattern [10, 20, 30] for 8 bytes.
        copy_backref(&mut buf, 2, 8).unwrap();
        assert_eq!(buf, vec![10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20]);
    }

    #[test]
    fn test_copy_backref_against_naive_byte_by_byte() {
        for distance in 1..=10 {
            for copy_len in 1..=50 {
                let initial = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
                let mut test_buf = initial.clone();
                let mut expected_buf = initial.clone();

                let copy_offset = distance - 1;
                copy_backref(&mut test_buf, copy_offset, copy_len).unwrap();

                let start = expected_buf.len() - distance;
                for i in 0..copy_len {
                    let b = expected_buf[start + i];
                    expected_buf.push(b);
                }

                assert_eq!(
                    test_buf, expected_buf,
                    "Failed for distance={}, copy_len={}",
                    distance, copy_len
                );
            }
        }
    }

    #[test]
    fn test_copy_backref_out_of_bounds() {
        let mut buf = vec![1, 2];
        let res = copy_backref(&mut buf, 2, 3); // distance 3 > len 2
        assert!(res.is_err());
    }
}
