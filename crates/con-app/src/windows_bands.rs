//! Disjoint physical-pixel strips for GPUI's immutable image atlas.
//! A full readback seeds all strips. Subsequent damage replaces only the
//! intersecting strips, never compositing new pixels over an older glyph.
pub(super) const HEIGHT: u32 = 128;

pub(super) fn replacements<'a>(
    width: u32,
    height: u32,
    patches: impl Iterator<Item = (u32, u32, &'a [u8])>,
    previous: impl Fn(usize) -> Option<&'a [u8]>,
) -> Option<Vec<(usize, Vec<u8>)>> {
    let stride = (width as usize).checked_mul(4)?;
    let len = stride.checked_mul(height as usize)?;
    if len == 0 || len > isize::MAX as usize {
        return None;
    }
    let mut changes = std::collections::BTreeMap::<usize, Vec<u8>>::new();
    for (top, rows, bytes) in patches {
        let end = top.checked_add(rows)?;
        if rows == 0 || end > height || bytes.len() != rows as usize * stride {
            return None;
        }
        for index in top / HEIGHT..end.div_ceil(HEIGHT) {
            let start = index * HEIGHT;
            let bottom = start.saturating_add(HEIGHT).min(height);
            let y = start.max(top);
            let count = (bottom.min(end) - y) as usize * stride;
            let src = (y - top) as usize * stride;
            let dst = (y - start) as usize * stride;
            let input = &bytes[src..src + count];
            let length = (bottom - start) as usize * stride;
            let index = index as usize;
            if count == length {
                changes.insert(index, input.to_vec());
            } else {
                let band = match changes.entry(index) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        let original = previous(index).filter(|b| b.len() == length)?;
                        entry.insert(original.to_vec())
                    }
                };
                band[dst..dst + count].copy_from_slice(input);
            }
        }
    }
    (!changes.is_empty()).then(|| changes.into_iter().collect())
}

/// Coalesce adjacent slices of the original texture into a single quad.
pub(super) fn ranges<T>(images: &[Option<T>]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut end = 0;
    std::iter::from_fn(move || {
        let first = end;
        let original = images.get(first)?.is_none();
        end += 1;
        while original && matches!(images.get(end), Some(None)) {
            end += 1;
        }
        Some((first, end))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_damage_matches_contiguous_replacement() {
        let height = HEIGHT * 3 + 9;
        let mut expected = vec![255u8; height as usize * 12];
        let initial = replacements(
            3,
            height,
            [(0, height, expected.as_slice())].into_iter(),
            |_| None,
        )
        .unwrap();
        let mut bands: Vec<_> = initial.into_iter().map(|(_, bytes)| bytes).collect();
        for top in 0..height {
            let rows = (height - top).min(21);
            let bytes = vec![0; rows as usize * 12];
            let patches = [(top, rows, bytes.as_slice()), (top, 1, &[42u8; 12][..])];
            let update = replacements(3, height, patches.into_iter(), |i| Some(&bands[i])).unwrap();
            assert!(update.len() <= 2);
            for (index, bytes) in update {
                bands[index] = bytes;
            }
            for (y, rows, bytes) in patches {
                expected[y as usize * 12..(y + rows) as usize * 12].copy_from_slice(bytes);
            }
            assert_eq!(bands.concat(), expected);
        }
    }

    #[test]
    fn missing_base_or_bad_tail_rejects_entire_transaction() {
        assert!(replacements(1, 256, [(120, 1, &[0; 4][..])].into_iter(), |_| None).is_none());
        assert!(
            replacements(
                1,
                256,
                [(0, 128, &[0; 512][..]), (255, 2, &[0; 8][..])].into_iter(),
                |_| None
            )
            .is_none()
        );
        assert!(replacements(1, 256, [(u32::MAX, 1, &[0; 4][..])].into_iter(), |_| None).is_none());
    }

    #[test]
    fn untouched_regions_share_a_quad_without_overlapping_overrides() {
        let strips = [None, None, Some(1), Some(2), None];
        assert_eq!(
            ranges(&strips).collect::<Vec<_>>(),
            [(0, 2), (2, 3), (3, 4), (4, 5)]
        );
        assert_eq!(ranges(&[None::<()>; 17]).collect::<Vec<_>>(), [(0, 17)]);
    }
    #[ignore = "manual replacement volume and CPU latency probe"]
    #[test]
    fn measure_patched_bytes() {
        for (width, height) in [(1280, 720), (1920, 1080), (3840, 2160)] {
            let initial = vec![255; (width * height * 4) as usize];
            let mut grid: Vec<_> = replacements(
                width,
                height,
                [(0, height, &initial[..])].into_iter(),
                |_| None,
            )
            .unwrap()
            .into_iter()
            .map(|(_, v)| v)
            .collect();
            let mut samples = Vec::new();
            let mut bytes = 0;
            for n in 0..320 {
                let top = n * 29 % (height - 20);
                let patch = vec![n as u8; (width * 4 * 20) as usize];
                let start = std::time::Instant::now();
                let changes =
                    replacements(width, height, [(top, 20, &patch[..])].into_iter(), |i| {
                        Some(&grid[i])
                    })
                    .unwrap();
                for (i, strip) in changes {
                    if n >= 20 {
                        bytes += strip.len()
                    };
                    grid[i] = strip;
                }
                if n >= 20 {
                    samples.push(start.elapsed().as_nanos());
                }
            }
            samples.sort_unstable();
            eprintln!(
                "{width}x{height} replacement bytes/frame={} full={} p50={} p95={} p99={} ns",
                bytes / 300,
                initial.len(),
                samples[149],
                samples[284],
                samples[296]
            );
        }
    }
}
