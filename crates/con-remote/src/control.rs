//! A serialized input lease for one terminal. Store it with the desktop surface.
//! Invoke write and desktop takeover on the same owner that emits local input.
use std::time::Instant;

use uuid::Uuid;

use crate::{
    Authority, Capability, DeviceId,
    input::{Input, InputCommand},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeaseId(Uuid);

impl LeaseId {
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputStatus {
    Applied,
    Duplicate,
    Unauthorized,
    LeaseLost,
    OutOfOrder,
}

struct Lease {
    id: LeaseId,
    owner: DeviceId,
    last_sequence: u64,
}

pub struct InputOwner {
    surface: Uuid,
    lease: Option<Lease>,
}

impl InputOwner {
    pub fn new(surface: Uuid) -> Self {
        Self {
            surface,
            lease: None,
        }
    }

    /// Called in response to a deliberate takeover action, never on reconnect.
    pub fn take_control(
        &mut self,
        authority: &Authority,
        owner: DeviceId,
        now: Instant,
    ) -> Option<LeaseId> {
        if !authority.permits(owner, self.surface, Capability::Control, now) {
            return None;
        }
        let id = LeaseId(Uuid::new_v4());
        self.lease = Some(Lease {
            id,
            owner,
            last_sequence: 0,
        });
        Some(id)
    }

    pub(crate) fn controls(&self, owner: DeviceId, lease: LeaseId) -> bool {
        self.lease
            .as_ref()
            .is_some_and(|candidate| candidate.owner == owner && candidate.id == lease)
    }

    pub fn desktop_input(&mut self) {
        self.lease = None;
    }

    pub fn dispatch<E>(
        &mut self,
        authority: &Authority,
        owner: DeviceId,
        command: InputCommand,
        now: Instant,
        write: impl FnOnce(Input) -> Result<(), E>,
    ) -> Result<InputStatus, E> {
        self.apply(
            authority,
            owner,
            command.lease_id,
            command.sequence,
            now,
            || write(command.input),
        )
    }

    /// Apply one batch under the desktop owner's serialization. A failed write
    /// may have changed the PTY, so it invalidates the lease. A lost reply can
    /// be retried only with the same lease and sequence.
    pub fn apply<E>(
        &mut self,
        authority: &Authority,
        owner: DeviceId,
        lease_id: LeaseId,
        sequence: u64,
        now: Instant,
        write: impl FnOnce() -> Result<(), E>,
    ) -> Result<InputStatus, E> {
        if !authority.permits(owner, self.surface, Capability::Control, now) {
            return Ok(InputStatus::Unauthorized);
        }
        let Some(lease) = &mut self.lease else {
            return Ok(InputStatus::LeaseLost);
        };
        if lease.id != lease_id || lease.owner != owner {
            return Ok(InputStatus::LeaseLost);
        }
        if sequence == 0 {
            return Ok(InputStatus::OutOfOrder);
        }
        if sequence <= lease.last_sequence {
            return Ok(InputStatus::Duplicate);
        }
        if lease.last_sequence.checked_add(1) != Some(sequence) {
            return Ok(InputStatus::OutOfOrder);
        }
        if let Err(error) = write() {
            self.lease = None;
            return Err(error);
        }
        lease.last_sequence = sequence;
        Ok(InputStatus::Applied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Principal, Scope};
    use std::time::Duration;

    #[test]
    fn input_is_at_most_once_and_loses_authority_on_desktop_input_or_revocation() {
        let now = Instant::now();
        let identity = Principal {
            issuer: "https://identity.example".into(),
            subject: "test".into(),
        };
        let mut authority = Authority::new(Duration::from_secs(60));
        let code = authority
            .begin_pairing(identity.clone(), Scope::Host, Capability::Control, now)
            .unwrap();
        let (device, _) = authority
            .redeem(code.expose(), &identity, now)
            .unwrap()
            .unwrap();
        let mut input = InputOwner::new(Uuid::new_v4());
        let lease = input.take_control(&authority, device, now).unwrap();

        assert_eq!(
            input.apply(&authority, device, lease, 2, now, || -> Result<(), ()> {
                panic!("out of order")
            }),
            Ok(InputStatus::OutOfOrder)
        );
        let mut writes = 0;
        assert_eq!(
            input.apply(&authority, device, lease, 1, now, || {
                writes += 1;
                Ok::<(), ()>(())
            }),
            Ok(InputStatus::Applied)
        );
        assert_eq!(
            input.apply(&authority, device, lease, 1, now, || -> Result<(), ()> {
                panic!("duplicate write")
            }),
            Ok(InputStatus::Duplicate)
        );
        assert_eq!(writes, 1);

        input.desktop_input();
        assert_eq!(
            input.apply(&authority, device, lease, 2, now, || -> Result<(), ()> {
                panic!("stale lease")
            }),
            Ok(InputStatus::LeaseLost)
        );
        let lease = input.take_control(&authority, device, now).unwrap();
        assert_eq!(
            input.apply(&authority, device, lease, 1, now, || Err("partial write")),
            Err("partial write")
        );
        assert_eq!(
            input.apply(&authority, device, lease, 1, now, || -> Result<(), ()> {
                panic!("ambiguous write retried")
            }),
            Ok(InputStatus::LeaseLost)
        );

        let lease = input.take_control(&authority, device, now).unwrap();
        authority.revoke(device).unwrap();
        assert_eq!(
            input.apply(&authority, device, lease, 1, now, || -> Result<(), ()> {
                panic!("revoked write")
            }),
            Ok(InputStatus::Unauthorized)
        );
    }
}
