//! Households, people, devices and tokens (C10). The owner pairs each
//! device once with a code shown on the device, and can revoke it.

use crate::config::Settings;
use crate::journal::Journal;
use crate::secret::{ct_eq, random_code, random_hex};
use crate::types::{DeviceKind, Role};
use crate::wire::Rec;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub household: u32,
    pub kind: DeviceKind,
    /// The person the channel vouches for: the phone's or the login's
    /// owner, or the wearer whose voice is enrolled.
    pub person: String,
    pub token: String,
    pub revoked: bool,
}

#[derive(Clone, Debug)]
pub struct PendingPair {
    pub code: String,
    pub handle: String,
    pub kind: DeviceKind,
    pub name: String,
    pub created_ms: u64,
    /// Token, once the owner confirmed.
    pub token: Option<String>,
}

pub struct Accounts {
    pub households: BTreeMap<u32, BTreeMap<String, Role>>,
    pub devices: BTreeMap<String, Device>,
    pub pairs: Vec<PendingPair>,
    journal: Journal,
}

/// The four devices of the fake world.
pub fn fixture_records() -> Vec<Rec> {
    let p = |hh: u32, name: &str, role: Role| Rec::new("person").with_num("hh", hh as u64).with("name", name).with("role", role.name());
    let d = |id: &str, hh: u32, kind: DeviceKind, person: &str, token: &str| {
        Rec::new("device").with("id", id).with_num("hh", hh as u64).with("kind", kind.name()).with("person", person).with("token", token)
    };
    vec![
        p(1, "alice", Role::Owner),
        p(1, "bob", Role::Member),
        p(1, "carol", Role::Member),
        p(2, "dave", Role::Owner),
        d("h1-alice-phone", 1, DeviceKind::Phone, "alice", "tok-alice-phone-7f3a9c"),
        d("h1-bob-cli", 1, DeviceKind::Computer, "bob", "tok-bob-cli-2b81e0"),
        d("h1-wearable", 1, DeviceKind::Wearable, "carol", "tok-wearable-c4d5e6"),
        d("h2-dave-phone", 2, DeviceKind::Phone, "dave", "tok-dave-phone-91aa07"),
    ]
}

fn clean_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .filter_map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_alphanumeric() {
                Some(c)
            } else if c == '-' || c == ' ' || c == '_' {
                Some('-')
            } else {
                None
            }
        })
        .take(24)
        .collect();
    if out.is_empty() {
        out.push_str("device");
    }
    out
}

impl Accounts {
    pub fn new(journal: Journal, recs: &[Rec]) -> Accounts {
        let mut a = Accounts { households: BTreeMap::new(), devices: BTreeMap::new(), pairs: Vec::new(), journal };
        for r in recs {
            a.apply(r);
        }
        a
    }

    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }

    fn apply(&mut self, r: &Rec) {
        match r.kind.as_str() {
            "person" => {
                if let (Some(hh), Some(role)) = (r.num("hh"), r.str("role").and_then(Role::parse)) {
                    self.households.entry(hh as u32).or_default().insert(r.s("name"), role);
                }
            }
            "device" => {
                if let (Some(hh), Some(kind)) = (r.num("hh"), r.str("kind").and_then(DeviceKind::parse)) {
                    let d = Device { id: r.s("id"), household: hh as u32, kind, person: r.s("person"), token: r.s("token"), revoked: false };
                    self.households.entry(hh as u32).or_default();
                    self.devices.insert(d.id.clone(), d);
                }
            }
            "revoke" => {
                if let Some(d) = self.devices.get_mut(r.str("id").unwrap_or("")) {
                    d.revoked = true;
                }
            }
            _ => {}
        }
    }

    pub fn commit(&mut self, r: Rec) -> std::io::Result<()> {
        self.journal.append(&r)?;
        self.apply(&r);
        Ok(())
    }

    /// The live device a token belongs to. Compares every token in
    /// constant time; an empty token never matches.
    pub fn authenticate(&self, token: &str) -> Option<&Device> {
        if token.is_empty() {
            return None;
        }
        let mut found = None;
        for d in self.devices.values() {
            if ct_eq(d.token.as_bytes(), token.as_bytes()) && !d.revoked {
                found = Some(d);
            }
        }
        found
    }

    pub fn role_of(&self, hh: u32, person: &str) -> Role {
        self.households.get(&hh).and_then(|p| p.get(person)).copied().unwrap_or(Role::Stranger)
    }

    pub fn household_devices(&self, hh: u32) -> Vec<&Device> {
        self.devices.values().filter(|d| d.household == hh).collect()
    }

    fn expire_pairs(&mut self, now: u64, s: &Settings) {
        self.pairs.retain(|p| now.saturating_sub(p.created_ms) < s.pair_code_ttl_ms);
    }

    /// A new device asks to be paired; it shows `code` and keeps `handle`.
    pub fn pair_request(&mut self, kind: DeviceKind, name: &str, now: u64, s: &Settings) -> Result<(String, String), String> {
        self.expire_pairs(now, s);
        if self.pairs.len() >= s.max_pending_pairs {
            return Err("too many devices are waiting to be paired; try again later".into());
        }
        let mut code;
        loop {
            code = random_code(s.pair_code_digits).map_err(|e| format!("no randomness: {e}"))?;
            if !self.pairs.iter().any(|p| p.code == code) {
                break;
            }
        }
        let handle = random_hex(s.token_bytes).map_err(|e| format!("no randomness: {e}"))?;
        self.pairs.push(PendingPair { code: code.clone(), handle: handle.clone(), kind, name: clean_name(name), created_ms: now, token: None });
        Ok((code, handle))
    }

    /// The owner types the code on their own device.
    pub fn pair_confirm(&mut self, owner: &Device, code: &str, person: &str, role: Role, now: u64, s: &Settings) -> Result<String, String> {
        self.expire_pairs(now, s);
        let hh = owner.household;
        if self.role_of(hh, &owner.person) != Role::Owner || owner.kind == DeviceKind::Wearable {
            return Err("only the owner's phone or computer can pair devices".into());
        }
        let person = clean_name(person);
        if role == Role::Stranger {
            return Err("a device must belong to a member or the owner".into());
        }
        if let Some(existing) = self.households.get(&hh).and_then(|p| p.get(&person)) {
            if *existing != role {
                return Err(format!("{} is already a {} in this household", person, existing.name()));
            }
        }
        let idx = self
            .pairs
            .iter()
            .position(|p| p.token.is_none() && ct_eq(p.code.as_bytes(), code.as_bytes()))
            .ok_or_else(|| "no device is waiting with that code".to_string())?;
        let token = random_hex(s.token_bytes).map_err(|e| format!("no randomness: {e}"))?;
        let mut n = 1;
        let base = format!("h{}-{}", hh, self.pairs[idx].name);
        let mut id = base.clone();
        while self.devices.contains_key(&id) {
            n += 1;
            id = format!("{base}-{n}");
        }
        if !self.households.get(&hh).map(|p| p.contains_key(&person)).unwrap_or(false) {
            self.commit(Rec::new("person").with_num("hh", hh as u64).with("name", &person).with("role", role.name()))
                .map_err(|e| e.to_string())?;
        }
        let kind = self.pairs[idx].kind;
        self.commit(
            Rec::new("device").with("id", &id).with_num("hh", hh as u64).with("kind", kind.name()).with("person", &person).with("token", &token),
        )
        .map_err(|e| e.to_string())?;
        self.pairs[idx].token = Some(token);
        Ok(id)
    }

    /// The new device collects its token with its handle.
    pub fn pair_claim(&mut self, handle: &str, now: u64, s: &Settings) -> Result<Option<String>, String> {
        self.expire_pairs(now, s);
        let idx = self
            .pairs
            .iter()
            .position(|p| ct_eq(p.handle.as_bytes(), handle.as_bytes()))
            .ok_or_else(|| "unknown or expired pairing".to_string())?;
        match self.pairs[idx].token.clone() {
            Some(t) => {
                self.pairs.remove(idx);
                Ok(Some(t))
            }
            None => Ok(None),
        }
    }

    pub fn revoke(&mut self, owner: &Device, device_id: &str) -> Result<(), String> {
        if self.role_of(owner.household, &owner.person) != Role::Owner || owner.kind == DeviceKind::Wearable {
            return Err("only the owner's phone or computer can revoke devices".into());
        }
        match self.devices.get(device_id) {
            Some(d) if d.household == owner.household => {}
            _ => return Err("no such device in your household".into()),
        }
        self.commit(Rec::new("revoke").with("id", device_id)).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fx() -> Accounts {
        Accounts::new(Journal::memory(), &fixture_records())
    }
    #[test]
    fn auth_and_roles() {
        let a = fx();
        let d = a.authenticate("tok-bob-cli-2b81e0").unwrap();
        assert_eq!(d.id, "h1-bob-cli");
        assert_eq!(a.role_of(1, "bob"), Role::Member);
        assert_eq!(a.role_of(2, "alice"), Role::Stranger);
        assert!(a.authenticate("").is_none());
        assert!(a.authenticate("tok-bob-cli-2b81e").is_none());
    }
    #[test]
    fn pair_flow_and_revoke() {
        let s = Settings::default();
        let mut a = fx();
        let (code, handle) = a.pair_request(DeviceKind::Computer, "Eve's Laptop!", 0, &s).unwrap();
        assert_eq!(a.pair_claim(&handle, 1, &s).unwrap(), None);
        let alice = a.devices["h1-alice-phone"].clone();
        let bob = a.devices["h1-bob-cli"].clone();
        assert!(a.pair_confirm(&bob, &code, "eve", Role::Member, 1, &s).is_err());
        let id = a.pair_confirm(&alice, &code, "eve", Role::Member, 1, &s).unwrap();
        assert_eq!(id, "h1-eves-laptop");
        let tok = a.pair_claim(&handle, 2, &s).unwrap().unwrap();
        assert_eq!(a.authenticate(&tok).unwrap().id, id);
        assert!(a.pair_claim(&handle, 3, &s).is_err());
        let dave = a.devices["h2-dave-phone"].clone();
        assert!(a.revoke(&dave, &id).is_err());
        a.revoke(&alice, &id).unwrap();
        assert!(a.authenticate(&tok).is_none());
    }
    #[test]
    fn pair_codes_expire_and_cap() {
        let s = Settings { max_pending_pairs: 2, ..Settings::default() };
        let mut a = fx();
        a.pair_request(DeviceKind::Phone, "a", 0, &s).unwrap();
        a.pair_request(DeviceKind::Phone, "b", 0, &s).unwrap();
        assert!(a.pair_request(DeviceKind::Phone, "c", 0, &s).is_err());
        assert!(a.pair_request(DeviceKind::Phone, "c", s.pair_code_ttl_ms + 1, &s).is_ok());
    }
}
