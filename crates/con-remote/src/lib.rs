//! Host-side authorization for a remote con session.
//!
//! The transport is responsible for authenticating the external identity,
//! using TLS, and enforcing same-origin browser requests. Callers must recheck
//! the grant before delivering terminal data or dispatching a remote action.
pub mod attachment;
pub mod cloudflare;
pub mod control;
mod grants;
pub mod http;
pub mod input;
pub mod push;

use std::time::{Duration, Instant};
use std::{collections::HashMap, io, path::Path, sync::Arc};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;

/// Lifetime of a desktop-approved workspace pairing, including its browser cookie.
pub const WORKSPACE_PAIRING_LIFETIME: Duration = Duration::from_hours(30 * 24);

const BOUND_PAIRING_LIFETIME: Duration = Duration::from_secs(120);
const MAX_DEVICES: usize = 16;
const CREDENTIAL_LENGTH: usize = 43;

/// The issuer and stable subject from the transport's validated identity.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Principal {
    pub issuer: String,
    pub subject: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    View,
    Control,
}

/// Scope approved by the person at the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Host,
    Surface(Uuid),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DeviceId(Uuid);

impl DeviceId {
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

/// A secret handed to the browser once for use as a session credential.
/// It intentionally has no Debug, Display, or serialization implementation.
pub struct Credential(String);

impl Credential {
    pub fn expose(&self) -> &str {
        &self.0
    }

    fn generate() -> Result<Self, getrandom::Error> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes)?;
        Ok(Self(URL_SAFE_NO_PAD.encode(bytes)))
    }
}

struct Pairing {
    id: Uuid,
    secret: [u8; 32],
    approval: PairingApproval,
    scope: Scope,
    capability: Capability,
    expires: Instant,
}

enum PairingApproval {
    Bound(Principal),
    Desktop(Option<DeviceClaim>),
}

struct DeviceClaim {
    request: PairingRequest,
    principal: Principal,
    proof: [u8; 32],
    approved: bool,
}

pub struct PairingOffer {
    pub id: Uuid,
    pub code: Credential,
}

#[derive(Clone)]
pub struct PairingRequest {
    pub id: Uuid,
    pub email: Option<String>,
    pub confirmation: String,
    pub scope: Scope,
    pub capability: Capability,
}

pub(crate) enum ClaimResult {
    Waiting(String),
    Paired(DeviceId, Credential),
}

/// Desktop-only view of a grant. This never contains authentication material.
pub struct PairedDevice {
    pub id: DeviceId,
    pub email: Option<String>,
    pub confirmation: Option<String>,
    pub scope: Scope,
    pub capability: Capability,
    pub paired_at: Instant,
    pub expires: Instant,
}

#[derive(Clone)]
struct Device {
    email: Option<String>,
    confirmation: Option<String>,
    paired_at: Instant,
    credential: [u8; 32],
    principal: Principal,
    scope: Scope,
    capability: Capability,
    expires: Instant,
    persisted_times: Option<(u64, u64)>,
    subscription: Option<Arc<push::PushSubscription>>,
}

pub struct Authority {
    pairing: Option<Pairing>,
    devices: HashMap<DeviceId, Device>,
    device_lifetime: Duration,
    store: Option<grants::GrantStore>,
}

impl Authority {
    pub fn new(device_lifetime: Duration) -> Self {
        Self {
            pairing: None,
            devices: HashMap::new(),
            device_lifetime,
            store: None,
        }
    }

    pub(crate) fn persistent(
        path: &Path,
        binding: [u8; 32],
        lifetime: Duration,
    ) -> io::Result<Self> {
        let (store, devices) = grants::GrantStore::open(path, binding, lifetime)?;
        Ok(Self {
            pairing: None,
            devices,
            device_lifetime: lifetime,
            store: Some(store),
        })
    }

    pub(crate) fn cookie_max_age(&self, id: DeviceId) -> Option<u64> {
        self.devices.get(&id)?.persisted_times?;
        Some(self.device_lifetime.as_secs())
    }

    /// Called only by the desktop pairing flow. Issuing a new code invalidates
    /// the old one, while keeping already approved devices connected.
    pub fn begin_pairing(
        &mut self,
        principal: Principal,
        scope: Scope,
        capability: Capability,
        now: Instant,
    ) -> Result<Credential, getrandom::Error> {
        self.start_pairing(PairingApproval::Bound(principal), scope, capability, now)
            .map(|offer| offer.code)
    }

    /// Start a pairing that requires a local approval after an authenticated
    /// browser claims the invitation.
    pub fn offer_pairing(
        &mut self,
        scope: Scope,
        capability: Capability,
        now: Instant,
    ) -> Result<PairingOffer, getrandom::Error> {
        self.start_pairing(PairingApproval::Desktop(None), scope, capability, now)
    }

    fn start_pairing(
        &mut self,
        approval: PairingApproval,
        scope: Scope,
        capability: Capability,
        now: Instant,
    ) -> Result<PairingOffer, getrandom::Error> {
        let code = Credential::generate()?;
        let id = Uuid::new_v4();
        let lifetime = match &approval {
            PairingApproval::Desktop(_) => Duration::from_mins(10),
            PairingApproval::Bound(_) => BOUND_PAIRING_LIFETIME,
        };
        self.pairing = Some(Pairing {
            id,
            secret: digest(code.expose()),
            approval,
            scope,
            capability,
            expires: now + lifetime,
        });
        Ok(PairingOffer { id, code })
    }

    /// Exchange a single-use code after external identity verification. The
    /// transport should return a private, HttpOnly session cookie.
    pub fn redeem(
        &mut self,
        code: &str,
        principal: &Principal,
        now: Instant,
    ) -> io::Result<Option<(DeviceId, Credential)>> {
        if !self.pairing.as_ref().is_some_and(|pairing| {
            pairing.expires > now
                && matches!(&pairing.approval, PairingApproval::Bound(bound) if bound == principal)
                && matches_secret(code, &pairing.secret)
        }) {
            return Ok(None);
        }
        self.issue_device(principal, now)
    }

    pub(crate) fn claim_pairing(
        &mut self,
        code: &str,
        proof: &str,
        principal: &Principal,
        email: Option<&str>,
        now: Instant,
    ) -> io::Result<Option<ClaimResult>> {
        let Some(pairing) = self.pairing.as_mut() else {
            return Ok(None);
        };
        if pairing.expires <= now
            || !matches_secret(code, &pairing.secret)
            || proof.len() != CREDENTIAL_LENGTH
        {
            return Ok(None);
        }
        let PairingApproval::Desktop(claim) = &mut pairing.approval else {
            return Ok(None);
        };
        let claim = claim.get_or_insert_with(|| {
            let id = pairing.id;
            let value = u32::from_be_bytes(id.as_bytes()[..4].try_into().expect("UUID prefix"));
            DeviceClaim {
                request: PairingRequest {
                    id,
                    email: email.map(str::to_owned),
                    confirmation: format!("{:06}", value % 1_000_000),
                    scope: pairing.scope,
                    capability: pairing.capability,
                },
                principal: principal.clone(),
                proof: digest(proof),
                approved: false,
            }
        });
        if &claim.principal != principal || !matches_secret(proof, &claim.proof) {
            return Ok(None);
        }
        if !claim.approved {
            return Ok(Some(ClaimResult::Waiting(
                claim.request.confirmation.clone(),
            )));
        }
        self.issue_device(principal, now)
            .map(|issued| issued.map(|(id, credential)| ClaimResult::Paired(id, credential)))
    }

    /// Withdraw a phone's invitation before a device credential is issued.
    /// A cancellation arriving ahead of the first POST also consumes the
    /// single-use invitation. Once claimed, only that browser can withdraw it.
    fn withdraw_claim(&mut self, code: &str, proof: &str, principal: &Principal, now: Instant) {
        let withdraw = self.pairing.as_ref().is_some_and(|offer| {
            offer.expires > now
                && proof.len() == CREDENTIAL_LENGTH
                && matches_secret(code, &offer.secret)
                && matches!(&offer.approval, PairingApproval::Desktop(claim)
                if claim.as_ref().is_none_or(|claim| {
                    &claim.principal == principal && matches_secret(proof, &claim.proof)
                }))
        });
        if withdraw {
            self.pairing = None;
        }
    }

    pub fn pairing_is_current(&self, id: Uuid, now: Instant) -> bool {
        self.pairing
            .as_ref()
            .is_some_and(|pairing| pairing.id == id && pairing.expires > now)
    }

    /// Cancel only this invitation while it still needs local approval.
    pub fn cancel_pairing(&mut self, id: Uuid) -> bool {
        let cancel = self.pairing.as_ref().is_some_and(|pairing| {
            pairing.id == id
                && matches!(&pairing.approval, PairingApproval::Desktop(claim)
                    if !claim.as_ref().is_some_and(|claim| claim.approved))
        });
        if cancel {
            self.pairing = None;
        }
        cancel
    }

    pub fn pending_pairing(&self, id: Uuid, now: Instant) -> Option<PairingRequest> {
        let pairing = self
            .pairing
            .as_ref()
            .filter(|pairing| pairing.id == id && pairing.expires > now)?;
        match &pairing.approval {
            PairingApproval::Desktop(Some(claim)) if !claim.approved => Some(claim.request.clone()),
            _ => None,
        }
    }

    pub fn resolve_pairing(&mut self, id: Uuid, approve: bool, now: Instant) -> bool {
        let Some(pairing) = self
            .pairing
            .as_mut()
            .filter(|pairing| pairing.expires > now)
        else {
            return false;
        };
        let PairingApproval::Desktop(Some(claim)) = &mut pairing.approval else {
            return false;
        };
        if claim.request.id != id || claim.approved {
            return false;
        }
        if approve {
            claim.approved = true;
        } else {
            self.pairing = None;
        }
        true
    }

    fn issue_device(
        &mut self,
        principal: &Principal,
        now: Instant,
    ) -> io::Result<Option<(DeviceId, Credential)>> {
        self.devices.retain(|_, device| device.expires > now);
        if self.devices.len() >= MAX_DEVICES {
            return Ok(None);
        }
        let credential =
            Credential::generate().map_err(|error| io::Error::other(error.to_string()))?;
        let id = DeviceId(Uuid::new_v4());
        let Some(expires) = now.checked_add(self.device_lifetime) else {
            return Ok(None);
        };
        let pairing = self.pairing.as_ref().expect("validated pending pairing");
        let (email, confirmation) = match &pairing.approval {
            PairingApproval::Desktop(Some(claim)) => (
                claim.request.email.clone(),
                Some(claim.request.confirmation.clone()),
            ),
            _ => (None, None),
        };
        let persisted_times = if self.store.is_some() && pairing.scope == Scope::Host {
            let issued = grants::unix_seconds()?;
            Some((
                issued,
                issued.saturating_add(self.device_lifetime.as_secs()),
            ))
        } else {
            None
        };
        let device = Device {
            email,
            confirmation,
            paired_at: now,
            credential: digest(credential.expose()),
            principal: principal.clone(),
            scope: pairing.scope,
            capability: pairing.capability,
            expires,
            persisted_times,
            subscription: None,
        };
        if let Some(store) = &self.store
            && persisted_times.is_some()
        {
            store.save(self.devices.iter().chain(std::iter::once((&id, &device))))?;
        }
        self.pairing = None;
        self.devices.insert(id, device);
        Ok(Some((id, credential)))
    }

    /// Authenticate a request or a new stream. Existing streams should retain
    /// the returned ID and call permits before each protected operation.
    pub fn authenticate(
        &self,
        secret: &str,
        principal: &Principal,
        now: Instant,
    ) -> Option<DeviceId> {
        if secret.len() != CREDENTIAL_LENGTH {
            return None;
        }
        let supplied = digest(secret);
        self.devices.iter().find_map(|(id, device)| {
            (device.expires > now
                && &device.principal == principal
                && bool::from(device.credential.ct_eq(&supplied)))
            .then_some(*id)
        })
    }

    /// Renew an authenticated host grant at most daily. Write the authorization
    /// before the caller extends the browser credential.
    pub(crate) fn renew_host_grant(&mut self, id: DeviceId, now: Instant) -> io::Result<bool> {
        let Some(store) = &self.store else {
            return Ok(false);
        };
        let Some(device) = self.devices.get_mut(&id) else {
            return Ok(false);
        };
        let Some((issued, previous)) = device.persisted_times else {
            return Ok(false);
        };
        let wall = grants::unix_seconds()?;
        let expires = wall.saturating_add(self.device_lifetime.as_secs());
        if device.expires <= now
            || expires.saturating_sub(previous) < Duration::from_hours(24).as_secs()
        {
            return Ok(false);
        }
        let old_deadline = device.expires;
        device.persisted_times = Some((issued, expires));
        device.expires = now + self.device_lifetime;
        if let Err(error) = store.save(self.devices.iter()) {
            let device = self.devices.get_mut(&id).expect("renewed device");
            device.persisted_times = Some((issued, previous));
            device.expires = old_deadline;
            return Err(error);
        }
        Ok(true)
    }

    pub fn permits(
        &self,
        id: DeviceId,
        surface: Uuid,
        capability: Capability,
        now: Instant,
    ) -> bool {
        self.devices.get(&id).is_some_and(|device| {
            device.expires > now
                && (device.scope == Scope::Host || device.scope == Scope::Surface(surface))
                && (device.capability == Capability::Control || capability == Capability::View)
        })
    }

    pub(crate) fn subscription(&self, device: DeviceId) -> Option<&Arc<push::PushSubscription>> {
        self.devices.get(&device)?.subscription.as_ref()
    }

    pub(crate) fn subscriptions(
        &self,
    ) -> impl Iterator<Item = (DeviceId, &Arc<push::PushSubscription>)> {
        self.devices.iter().filter_map(|(&id, device)| {
            device
                .subscription
                .as_ref()
                .map(|subscription| (id, subscription))
        })
    }

    pub(crate) fn set_subscription(
        &mut self,
        id: DeviceId,
        subscription: Option<Arc<push::PushSubscription>>,
    ) -> io::Result<()> {
        let mut device = self
            .devices
            .get(&id)
            .ok_or_else(|| io::Error::other("Unknown mobile device"))?
            .clone();
        if subscription.is_none() && device.subscription.is_none() {
            return Ok(());
        }
        device.subscription = subscription;
        if let Some(store) = &self.store
            && device.persisted_times.is_some()
        {
            store.save(
                self.devices
                    .iter()
                    .filter(|(key, _)| **key != id)
                    .chain(std::iter::once((&id, &device))),
            )?;
        }
        self.devices.insert(id, device);
        Ok(())
    }

    pub(crate) fn prune_expired(&mut self, now: Instant) {
        self.devices.retain(|_, device| device.expires > now);
    }

    pub fn paired_devices(&self, now: Instant) -> Vec<PairedDevice> {
        let mut devices: Vec<_> = self
            .devices
            .iter()
            .filter(|(_, device)| device.expires > now)
            .map(|(&id, device)| PairedDevice {
                id,
                email: device.email.clone(),
                confirmation: device.confirmation.clone(),
                scope: device.scope,
                capability: device.capability,
                paired_at: device.paired_at,
                expires: device.expires,
            })
            .collect();
        devices.sort_by_key(|device| (std::cmp::Reverse(device.paired_at), device.id.as_uuid()));
        devices
    }

    pub fn revoke(&mut self, id: DeviceId) -> io::Result<bool> {
        let Some(device) = self.devices.get(&id) else {
            return Ok(false);
        };
        if let Some(store) = &self.store
            && device.persisted_times.is_some()
        {
            store.save(self.devices.iter().filter(|(key, _)| **key != id))?;
        }
        self.devices.remove(&id);
        Ok(true)
    }

    pub(crate) fn forget_devices(&mut self) -> io::Result<()> {
        if let Some(store) = &self.store {
            store.save(std::iter::empty())?;
        }
        self.disable();
        Ok(())
    }

    pub fn disable(&mut self) {
        self.pairing = None;
        self.devices.clear();
        self.store = None;
    }
}

fn digest(secret: &str) -> [u8; 32] {
    Sha256::digest(secret.as_bytes()).into()
}

fn matches_secret(supplied: &str, expected: &[u8; 32]) -> bool {
    supplied.len() == CREDENTIAL_LENGTH && bool::from(digest(supplied).ct_eq(expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn principal(subject: &str) -> Principal {
        Principal {
            issuer: "https://identity.example".into(),
            subject: subject.into(),
        }
    }

    #[test]
    fn active_host_grants_renew_on_disk_without_changing_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grants.json");
        let lifetime = WORKSPACE_PAIRING_LIFETIME;
        let mut authority = Authority::persistent(&path, [0; 32], lifetime).unwrap();
        let now = Instant::now();
        let identity = principal("phone");
        let code = authority
            .begin_pairing(identity.clone(), Scope::Host, Capability::View, now)
            .unwrap();
        let (id, secret) = authority
            .redeem(code.expose(), &identity, now)
            .unwrap()
            .unwrap();
        assert!(!authority.renew_host_grant(id, now).unwrap());

        let grant = authority.devices.get_mut(&id).unwrap();
        let (issued, expires) = grant.persisted_times.unwrap();
        grant.persisted_times = Some((issued - 86400, expires - 86400));
        grant.expires -= Duration::from_hours(24);
        assert!(authority.renew_host_grant(id, now).unwrap());
        assert!(!authority.renew_host_grant(id, now).unwrap());
        drop(authority);

        let mut restored = Authority::persistent(&path, [0; 32], lifetime).unwrap();
        let later = Instant::now() + lifetime - Duration::from_hours(12);
        assert_eq!(
            restored.authenticate(secret.expose(), &identity, later),
            Some(id)
        );
        assert!(restored.revoke(id).unwrap());
        assert!(!restored.renew_host_grant(id, now).unwrap());
    }

    #[test]
    fn code_is_single_use_and_bound_to_the_verified_identity() {
        let now = Instant::now();
        let identity = principal("local-user");
        let mut authority = Authority::new(Duration::from_secs(600));
        let surface = Uuid::new_v4();
        let code = authority
            .begin_pairing(
                identity.clone(),
                Scope::Surface(surface),
                Capability::View,
                now,
            )
            .unwrap();
        assert!(
            authority
                .redeem(code.expose(), &principal("other-user"), now)
                .unwrap()
                .is_none()
        );
        let (id, credential) = authority
            .redeem(code.expose(), &identity, now)
            .unwrap()
            .unwrap();
        assert!(
            authority
                .redeem(code.expose(), &identity, now)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            authority.authenticate(credential.expose(), &identity, now),
            Some(id)
        );
        assert!(authority.permits(id, surface, Capability::View, now));
        assert!(!authority.permits(id, surface, Capability::Control, now));
        assert!(!authority.permits(id, Uuid::new_v4(), Capability::View, now));
        assert!(authority.revoke(id).unwrap());
        assert!(!authority.permits(id, surface, Capability::View, now));
        assert!(
            authority
                .authenticate(credential.expose(), &identity, now)
                .is_none()
        );
    }

    #[test]
    fn canceling_an_invitation_does_not_cancel_its_replacement_or_an_approved_claim() {
        let now = Instant::now();
        let mut authority = Authority::new(Duration::from_mins(10));
        let first = authority
            .offer_pairing(Scope::Host, Capability::View, now)
            .unwrap();
        let second = authority
            .offer_pairing(Scope::Host, Capability::View, now)
            .unwrap();
        assert!(!authority.cancel_pairing(first.id));
        assert!(authority.cancel_pairing(second.id));
        assert!(!authority.pairing_is_current(second.id, now));

        let third = authority
            .offer_pairing(Scope::Host, Capability::View, now)
            .unwrap();
        let account = principal("paired-user");
        let proof = Credential::generate().unwrap();
        assert!(matches!(
            authority
                .claim_pairing(
                    third.code.expose(),
                    proof.expose(),
                    &account,
                    Some("phone@example.test"),
                    now
                )
                .unwrap(),
            Some(ClaimResult::Waiting(_))
        ));
        assert!(authority.resolve_pairing(third.id, true, now));
        assert!(!authority.cancel_pairing(third.id));
        assert!(matches!(
            authority
                .claim_pairing(
                    third.code.expose(),
                    proof.expose(),
                    &account,
                    Some("phone@example.test"),
                    now
                )
                .unwrap(),
            Some(ClaimResult::Paired(_, _))
        ));
    }

    #[test]
    fn desktop_offer_remains_scannable_for_ten_minutes() {
        let now = Instant::now();
        let mut authority = Authority::new(Duration::from_hours(12));
        let offer = authority
            .offer_pairing(Scope::Host, Capability::View, now)
            .unwrap();
        assert!(authority.pairing_is_current(offer.id, now + Duration::from_secs(599)));
        assert!(!authority.pairing_is_current(offer.id, now + Duration::from_secs(600)));
    }

    #[test]
    fn expired_pairings_and_device_grants_fail_closed() {
        let now = Instant::now();
        let identity = principal("local-user");
        let mut authority = Authority::new(Duration::from_secs(600));
        let code = authority
            .begin_pairing(identity.clone(), Scope::Host, Capability::Control, now)
            .unwrap();
        let later = now + BOUND_PAIRING_LIFETIME;
        assert!(
            authority
                .redeem(code.expose(), &identity, later)
                .unwrap()
                .is_none()
        );
        let code = authority
            .begin_pairing(identity.clone(), Scope::Host, Capability::Control, later)
            .unwrap();
        let (id, credential) = authority
            .redeem(code.expose(), &identity, later)
            .unwrap()
            .unwrap();
        let expires = later + Duration::from_secs(600);
        assert!(!authority.permits(id, Uuid::new_v4(), Capability::Control, expires));
        assert!(
            authority
                .authenticate(credential.expose(), &identity, expires)
                .is_none()
        );
    }
}
