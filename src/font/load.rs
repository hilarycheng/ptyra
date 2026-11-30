use std::io::Read;

/// Bound Vec capacity as well as length; callers include one overflow sentinel byte.
pub(crate) fn read_bounded(
    mut reader: impl Read,
    bytes: &mut Vec<u8>,
    limit: usize,
) -> std::io::Result<()> {
    let mut chunk = [0; 16 * 1024];
    while bytes.len() < limit {
        let available = chunk.len().min(limit - bytes.len());
        let count = match reader.read(&mut chunk[..available]) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let needed = bytes.len() + count;
        if needed > bytes.capacity() {
            let capacity = needed.max(bytes.capacity().saturating_mul(2)).min(limit);
            bytes
                .try_reserve_exact(capacity - bytes.len())
                .map_err(|_| std::io::ErrorKind::OutOfMemory)?;
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
    *bytes = std::mem::take(bytes).into_boxed_slice().into_vec();
    Ok(())
}
