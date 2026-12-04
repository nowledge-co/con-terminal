//! Short-lived image tickets for a paired, authorized terminal.
//! The HTTP adapter must cap request bodies before allocating them. A ticket
//! is consumed only by explicit attachment input on the bound surface.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::{Authority, Capability, DeviceId};

pub const MAX_IMAGE_BYTES: usize = 10_000_000;
const MAX_PENDING_BYTES: usize = 24_000_000;
const MAX_PENDING_IMAGES: usize = 24;
const IMAGE_LIFETIME: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl ImageFormat {
    fn detect(data: &[u8]) -> Option<Self> {
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if data.starts_with(b"\xff\xd8\xff") {
            Some(Self::Jpeg)
        } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else {
            None
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }
}

/// Encoded bytes remain opaque. Any destination that decodes the image must
/// enforce its own pixel and frame count limits.
pub struct EncodedImage {
    pub format: ImageFormat,
    pub bytes: Vec<u8>,
}

struct PendingImage {
    owner: DeviceId,
    surface: Uuid,
    expires: Instant,
    image: EncodedImage,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StageError {
    Unauthorized,
    InvalidImage,
    Capacity,
}

#[derive(Default)]
pub struct ImageStaging {
    pending: HashMap<Uuid, PendingImage>,
    bytes: usize,
}

impl ImageStaging {
    pub fn stage(
        &mut self,
        authority: &Authority,
        owner: DeviceId,
        surface: Uuid,
        body: Vec<u8>,
        now: Instant,
    ) -> Result<Uuid, StageError> {
        if !authority.permits(owner, surface, Capability::Control, now) {
            return Err(StageError::Unauthorized);
        }
        if body.len() > MAX_IMAGE_BYTES {
            return Err(StageError::InvalidImage);
        }
        let format = ImageFormat::detect(&body).ok_or(StageError::InvalidImage)?;
        self.prune(authority, now);
        if self.pending.len() >= MAX_PENDING_IMAGES || body.len() > MAX_PENDING_BYTES - self.bytes {
            return Err(StageError::Capacity);
        }
        let id = Uuid::new_v4();
        self.bytes += body.len();
        self.pending.insert(
            id,
            PendingImage {
                owner,
                surface,
                expires: now + IMAGE_LIFETIME,
                image: EncodedImage {
                    format,
                    bytes: body,
                },
            },
        );
        Ok(id)
    }

    pub fn take(
        &mut self,
        authority: &Authority,
        owner: DeviceId,
        surface: Uuid,
        ticket: Uuid,
        now: Instant,
    ) -> Option<EncodedImage> {
        self.prune(authority, now);
        let entry = self.pending.get(&ticket)?;
        if entry.owner != owner || entry.surface != surface {
            return None;
        }
        let entry = self.pending.remove(&ticket)?;
        self.bytes -= entry.image.bytes.len();
        Some(entry.image)
    }

    pub fn prune(&mut self, authority: &Authority, now: Instant) {
        self.pending.retain(|_, entry| {
            let keep = entry.expires > now
                && authority.permits(entry.owner, entry.surface, Capability::Control, now);
            if !keep {
                self.bytes -= entry.image.bytes.len();
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Principal, Scope};

    fn device(authority: &mut Authority, now: Instant) -> DeviceId {
        let identity = Principal {
            issuer: "https://identity.example".into(),
            subject: "fixture".into(),
        };
        let code = authority
            .begin_pairing(identity.clone(), Scope::Host, Capability::Control, now)
            .unwrap();
        authority
            .redeem(code.expose(), &identity, now)
            .unwrap()
            .unwrap()
            .0
    }

    #[test]
    fn ticket_is_single_use_bound_to_the_surface_and_revoked_with_the_device() {
        let now = Instant::now();
        let mut authority = Authority::new(Duration::from_secs(600));
        let owner = device(&mut authority, now);
        let other = device(&mut authority, now);
        let surface = Uuid::new_v4();
        let mut staging = ImageStaging::default();
        let png = b"\x89PNG\r\n\x1a\n".to_vec();

        assert_eq!(
            staging.stage(&authority, owner, surface, b"<svg/>".to_vec(), now),
            Err(StageError::InvalidImage)
        );
        let id = staging
            .stage(&authority, owner, surface, png.clone(), now)
            .unwrap();
        assert!(staging.take(&authority, other, surface, id, now).is_none());
        assert!(
            staging
                .take(&authority, owner, Uuid::new_v4(), id, now)
                .is_none()
        );
        assert_eq!(
            staging
                .take(&authority, owner, surface, id, now)
                .unwrap()
                .format,
            ImageFormat::Png
        );
        assert!(staging.take(&authority, owner, surface, id, now).is_none());

        let id = staging.stage(&authority, owner, surface, png, now).unwrap();
        authority.revoke(owner);
        assert!(staging.take(&authority, owner, surface, id, now).is_none());
        assert_eq!(staging.bytes, 0);
    }
}
