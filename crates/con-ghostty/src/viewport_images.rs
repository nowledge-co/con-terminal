//! Ghostty snapshot v1 emits visible Kitty payloads immediately after READY.
//! Extend only the decoder-validated prefix, never through a partial record
//! or into history. The receiving Ghostty decoder checks each record's CRC.
pub(crate) fn viewport_end(snapshot: &[u8], ready: usize) -> usize {
    if !snapshot.starts_with(b"GHOSTSNP\x01\x00") {
        return ready;
    }
    let mut end = ready;
    while let Some([9, 0, a, b, c, d, _, _, _, _, rest @ ..]) = snapshot.get(end..) {
        let size = u32::from_le_bytes([*a, *b, *c, *d]) as usize;
        if size > rest.len() {
            break;
        }
        end += 10 + size;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_only_complete_viewport_payloads() {
        let mut bytes = b"GHOSTSNP\x01\x00".to_vec();
        let ready = bytes.len();
        let image = [9, 0, 1, 0, 0, 0, 0, 0, 0, 0, 42];
        bytes.extend(image);
        bytes.extend(image);
        let end = bytes.len();
        assert_eq!(viewport_end(&bytes[..end - 1], ready), ready + image.len());
        bytes.extend([4, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        bytes.extend(image);
        assert_eq!(viewport_end(&bytes, ready), end);
        bytes[8] = 2;
        assert_eq!(viewport_end(&bytes, ready), ready);
    }
}
