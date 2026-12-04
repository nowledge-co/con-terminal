//! A private, single-writer store for approved host grants. Invitation secrets,
//! cookies and live terminal leases never enter this file.
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Capability, Device, DeviceId, MAX_DEVICES, Principal, Scope, push::PushSubscription};

const VERSION: u32 = 1;
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Deserialize, Serialize)]
pub(super) struct Record {
    pub id: Uuid,
    pub credential: [u8; 32],
    pub principal: Principal,
    pub capability: Capability,
    pub email: Option<String>,
    pub confirmation: Option<String>,
    pub issued: u64,
    pub expires: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subscription: Option<StoredSubscription>,
}

#[derive(Deserialize, Serialize)]
struct StoredSubscription {
    application_server_key: String,
    endpoint: webpush::Subscription,
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    version: u32,
    binding: [u8; 32],
    devices: Vec<Record>,
}

pub(super) struct GrantStore {
    _lock: File,
    path: PathBuf,
    binding: [u8; 32],
}

pub(super) fn unix_seconds() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|time| time.as_secs())
        .map_err(io::Error::other)
}

impl GrantStore {
    pub fn open(
        path: &Path,
        binding: [u8; 32],
        lifetime: Duration,
    ) -> io::Result<(Self, HashMap<DeviceId, Device>)> {
        let parent = path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Missing mobile data directory")
            })?;
        fs::create_dir_all(parent)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let lock = options.open(path.with_extension("lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        let store = Self {
            _lock: lock,
            path: path.into(),
            binding,
        };
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok((store, HashMap::new()));
            }
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid mobile device store");
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid());
        }
        let snapshot: Snapshot = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if snapshot.version != VERSION || snapshot.devices.len() > MAX_DEVICES {
            return Err(invalid());
        }
        if snapshot.binding != binding {
            // Changing the Access application forgets the old authorization.
            store.save(std::iter::empty())?;
            return Ok((store, HashMap::new()));
        }
        let wall = unix_seconds()?;
        let now = Instant::now();
        let mut devices = HashMap::new();
        for record in snapshot.devices {
            if record.issued > wall || record.expires <= wall {
                continue;
            }
            let Some(validity) = record.expires.checked_sub(record.issued) else {
                return Err(invalid());
            };
            let remaining = Duration::from_secs(record.expires - wall).min(lifetime);
            let issued = now
                .checked_sub(Duration::from_secs(wall - record.issued))
                .unwrap_or(now);
            if validity == 0
                || devices
                    .insert(
                        DeviceId(record.id),
                        Device {
                            credential: record.credential,
                            principal: record.principal,
                            capability: record.capability,
                            scope: Scope::Host,
                            email: record.email,
                            confirmation: record.confirmation,
                            paired_at: issued,
                            expires: now + remaining,
                            persisted_times: Some((record.issued, record.expires)),
                            subscription: record
                                .subscription
                                .and_then(|saved| {
                                    PushSubscription::validate(
                                        saved.endpoint,
                                        &saved.application_server_key,
                                    )
                                })
                                .map(Arc::new),
                        },
                    )
                    .is_some()
            {
                return Err(invalid());
            }
        }
        Ok((store, devices))
    }

    pub fn save<'a>(
        &self,
        entries: impl Iterator<Item = (&'a DeviceId, &'a Device)>,
    ) -> io::Result<()> {
        let devices = entries
            .filter_map(|(id, device)| {
                let (issued, expires) = device.persisted_times?;
                Some(Record {
                    id: id.0,
                    credential: device.credential,
                    principal: device.principal.clone(),
                    capability: device.capability,
                    email: device.email.clone(),
                    confirmation: device.confirmation.clone(),
                    issued,
                    expires,
                    subscription: device
                        .subscription
                        .as_deref()
                        .map(|value| StoredSubscription {
                            application_server_key: value.application_server_key().into(),
                            endpoint: value.raw().clone(),
                        }),
                })
            })
            .collect();
        let snapshot = Snapshot {
            version: VERSION,
            binding: self.binding,
            devices,
        };
        let mut staged =
            tempfile::NamedTempFile::new_in(self.path.parent().expect("store directory"))?;
        let bytes = serde_json::to_vec(&snapshot)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Mobile device store is too large",
            ));
        }
        staged.write_all(&bytes)?;
        staged.as_file().sync_all()?;
        staged.persist(&self.path)?;
        #[cfg(unix)]
        {
            // The rename has committed. Also flush its directory where supported.
            if let Ok(directory) = File::open(self.path.parent().expect("store directory")) {
                let _ = directory.sync_all();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Authority;

    #[test]
    fn device_store_rejects_parallel_writers_and_forgets_a_changed_access_application() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("mobile-devices.json");
        let lifetime = Duration::from_mins(5);
        let mut authority = Authority::persistent(&path, [0; 32], lifetime).unwrap();
        assert!(Authority::persistent(&path, [0; 32], lifetime).is_err());
        let now = Instant::now();
        let principal = Principal {
            issuer: "fixture".into(),
            subject: "phone".into(),
        };
        for scope in [Scope::Host, Scope::Surface(Uuid::new_v4())] {
            let code = authority
                .begin_pairing(principal.clone(), scope, Capability::Control, now)
                .unwrap();
            authority
                .redeem(code.expose(), &principal, now)
                .unwrap()
                .unwrap();
        }
        assert_eq!(authority.paired_devices(now).len(), 2);
        authority.disable();
        let mut reopened = Authority::persistent(&path, [0; 32], lifetime).unwrap();
        assert_eq!(reopened.paired_devices(Instant::now()).len(), 1);
        reopened.disable();
        let changed = Authority::persistent(&path, [1; 32], lifetime).unwrap();
        assert!(changed.paired_devices(Instant::now()).is_empty());
        drop(changed);
        let reverted = Authority::persistent(&path, [0; 32], lifetime).unwrap();
        assert!(reverted.paired_devices(Instant::now()).is_empty());
    }
}
