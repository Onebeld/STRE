/// A special value of the relative offset indicating “NULL” (0x8000_0000).
pub const RELOFFSET_NULL: i32 = i32::MIN;

/// Calculates the target absolute offset in the stream from the base field position and the signed offset.
#[inline]
pub const fn resolve_rel_offset(base_pos: u64, rel_offset: i32) -> Option<u64> {
    if rel_offset == RELOFFSET_NULL {
        None
    } else {
        Some(base_pos.wrapping_add_signed(rel_offset as i64))
    }
}