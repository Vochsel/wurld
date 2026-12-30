//! Shared record envelope for the WTR1 tree and WSM1 structure archives.
//! Each named entry can be decompressed independently.
use wurld_core::Vec3;
use wurld_graph::CookError;

pub(crate) fn take<'a>(src: &mut &'a [u8], n: usize) -> Result<&'a [u8], CookError> {
    let (head, tail) = src.split_at_checked(n).ok_or("truncated landscape record")?;
    *src = tail;
    Ok(head)
}

pub(crate) fn word(src: &mut &[u8]) -> Result<u32, CookError> {
    Ok(u32::from_le_bytes(take(src, 4)?.try_into()?))
}

pub(crate) fn record<'a>(archive: &'a [u8], magic: &[u8; 4], key: &str) -> Result<&'a [u8], CookError> {
    let mut entries = archive
        .strip_prefix(magic.as_slice())
        .ok_or("invalid landscape archive header")?;
    while !entries.is_empty() {
        let len = take(&mut entries, 1)?[0] as usize;
        let name = take(&mut entries, len)?;
        let bytes = word(&mut entries)? as usize;
        let stream = take(&mut entries, bytes)?;
        if name == key.as_bytes() {
            return Ok(stream);
        }
    }
    Err(format!("missing record `{key}`").into())
}

pub(crate) fn pigment(data: &[u8]) -> Vec3 {
    let c = Vec3::new(data[0] as f32, data[1] as f32, data[2] as f32) / 255.0;
    c * c
}
