//! Private temporary files for image paste. A ticket can be delivered to one
//! terminal under the input lease that uploaded it.
use std::{
    collections::HashMap,
    io::{self, Cursor, Write},
    path::Path,
    time::{Duration, Instant},
};

use image::{ImageFormat, ImageReader};
use tempfile::NamedTempFile;
use uuid::Uuid;

use crate::{Authority, Capability, DeviceId, control::LeaseId};

pub const MAX_IMAGE_BYTES: usize = 10_000_000;
const MAX_STAGED_BYTES: usize = 24_000_000;
const MAX_STAGED_IMAGES: usize = 24;
const PENDING_LIFETIME: Duration = Duration::from_secs(120);
const DELIVERED_LIFETIME: Duration = Duration::from_secs(30 * 60);

pub(crate) struct ImageFile {
    file: NamedTempFile,
    bytes: usize,
}

impl ImageFile {
    pub(crate) fn prepare(data: &[u8]) -> Result<Self, PrepareError> {
        if data.len() > MAX_IMAGE_BYTES {
            return Err(PrepareError::InvalidImage);
        }
        let (format, suffix) = image_format(data).ok_or(PrepareError::InvalidImage)?;
        let (width, height) = ImageReader::with_format(Cursor::new(data), format)
            .into_dimensions()
            .map_err(|_| PrepareError::InvalidImage)?;
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 32_000_000 {
            return Err(PrepareError::InvalidImage);
        }
        let mut file = tempfile::Builder::new()
            .prefix("con-image-")
            .suffix(suffix)
            .tempfile()?;
        file.write_all(data)?;
        file.flush()?;
        Ok(Self {
            file,
            bytes: data.len(),
        })
    }

    pub(crate) fn path(&self) -> &Path {
        self.file.path()
    }
}

pub(crate) enum PrepareError {
    InvalidImage,
    Unavailable,
}

impl From<io::Error> for PrepareError {
    fn from(_: io::Error) -> Self {
        Self::Unavailable
    }
}

fn image_format(data: &[u8]) -> Option<(ImageFormat, &'static str)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some((ImageFormat::Png, ".png"))
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some((ImageFormat::Jpeg, ".jpg"))
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        Some((ImageFormat::WebP, ".webp"))
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some((ImageFormat::Gif, ".gif"))
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageScope {
    pub owner: DeviceId,
    pub surface: Uuid,
    pub lease: LeaseId,
}

struct Attachment {
    scope: ImageScope,
    expires: Instant,
    image: ImageFile,
}

#[derive(Default)]
pub(crate) struct ImageStaging {
    pending: HashMap<Uuid, Attachment>,
    delivered: Vec<Attachment>,
}

impl ImageStaging {
    pub(crate) fn stage(
        &mut self,
        authority: &Authority,
        scope: ImageScope,
        image: ImageFile,
        now: Instant,
    ) -> Option<Uuid> {
        self.prune(authority, now);
        let images = self.pending.values().chain(self.delivered.iter());
        let (count, total) = images.fold((0, 0), |(count, bytes), entry| {
            (count + 1, bytes + entry.image.bytes)
        });
        if count >= MAX_STAGED_IMAGES || image.bytes > MAX_STAGED_BYTES - total {
            return None;
        }
        let ticket = Uuid::new_v4();
        self.pending.insert(
            ticket,
            Attachment {
                scope,
                expires: now + PENDING_LIFETIME,
                image,
            },
        );
        Some(ticket)
    }

    pub(crate) fn take(
        &mut self,
        scope: ImageScope,
        ticket: Uuid,
        now: Instant,
    ) -> Option<ImageFile> {
        let entry = self.pending.get(&ticket)?;
        if entry.scope != scope || entry.expires <= now {
            return None;
        }
        self.pending.remove(&ticket).map(|entry| entry.image)
    }

    /// Keep the inserted path readable while the user submits their command.
    pub(crate) fn delivered(&mut self, scope: ImageScope, image: ImageFile, now: Instant) {
        self.delivered.push(Attachment {
            scope,
            expires: now + DELIVERED_LIFETIME,
            image,
        });
    }

    pub(crate) fn prune(&mut self, authority: &Authority, now: Instant) {
        let keep = |entry: &Attachment| {
            entry.expires > now
                && authority.permits(
                    entry.scope.owner,
                    entry.scope.surface,
                    Capability::Control,
                    now,
                )
        };
        self.pending.retain(|_, entry| keep(entry));
        self.delivered.retain(keep);
    }

    pub(crate) fn discard_pending(&mut self, surface: Uuid) {
        self.pending
            .retain(|_, entry| entry.scope.surface != surface);
    }

    pub(crate) fn unpublish(&mut self, surface: Uuid) {
        self.pending
            .retain(|_, entry| entry.scope.surface != surface);
        self.delivered
            .retain(|entry| entry.scope.surface != surface);
    }
}
