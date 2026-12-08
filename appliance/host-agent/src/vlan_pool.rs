//! Deterministic VLAN allocator for isolated OVS links (range 100..=4000).

use std::collections::{BTreeSet, HashMap};

use crate::error::{HostError, HostResult};

pub const VLAN_MIN: u16 = 100;
pub const VLAN_MAX: u16 = 4000;

#[derive(Debug, Default, Clone)]
pub struct VlanPool {
    /// Allocated VLAN IDs.
    allocated: BTreeSet<u16>,
    /// Optional reverse index link_id → vlan (owned by HostResourceState normally).
    by_link: HashMap<String, u16>,
}

impl VlanPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn capacity(&self) -> usize {
        (VLAN_MAX - VLAN_MIN + 1) as usize
    }

    pub fn allocated_count(&self) -> usize {
        self.allocated.len()
    }

    pub fn is_allocated(&self, vlan: u16) -> bool {
        self.allocated.contains(&vlan)
    }

    pub fn vlan_for_link(&self, link_id: &str) -> Option<u16> {
        self.by_link.get(link_id).copied()
    }

    /// Allocate the lowest free VLAN in range, or return existing mapping for `link_id`.
    pub fn allocate_for_link(&mut self, link_id: &str) -> HostResult<u16> {
        if let Some(existing) = self.by_link.get(link_id).copied() {
            return Ok(existing);
        }
        let vlan = self.allocate_next()?;
        self.by_link.insert(link_id.to_string(), vlan);
        Ok(vlan)
    }

    pub fn allocate_next(&mut self) -> HostResult<u16> {
        for vlan in VLAN_MIN..=VLAN_MAX {
            if !self.allocated.contains(&vlan) {
                self.allocated.insert(vlan);
                return Ok(vlan);
            }
        }
        Err(HostError::VlanPoolExhausted)
    }

    /// Reserve a specific VLAN (e.g. restore from disk). Fails if taken by another link.
    pub fn reserve(&mut self, link_id: &str, vlan: u16) -> HostResult<()> {
        validate_vlan_in_range(vlan)?;
        if let Some(existing) = self.by_link.get(link_id).copied() {
            if existing == vlan {
                self.allocated.insert(vlan);
                return Ok(());
            }
            return Err(HostError::InvalidArgument(format!(
                "link '{link_id}' già associato a VLAN {existing}"
            )));
        }
        if self.allocated.contains(&vlan) {
            return Err(HostError::InvalidArgument(format!(
                "VLAN {vlan} già allocata"
            )));
        }
        self.allocated.insert(vlan);
        self.by_link.insert(link_id.to_string(), vlan);
        Ok(())
    }

    pub fn release_link(&mut self, link_id: &str) -> Option<u16> {
        let vlan = self.by_link.remove(link_id)?;
        self.allocated.remove(&vlan);
        Some(vlan)
    }

    pub fn release_vlan(&mut self, vlan: u16) {
        self.allocated.remove(&vlan);
        self.by_link.retain(|_, v| *v != vlan);
    }

    pub fn clear(&mut self) {
        self.allocated.clear();
        self.by_link.clear();
    }
}

pub fn validate_vlan_in_range(vlan: u16) -> HostResult<()> {
    if !(VLAN_MIN..=VLAN_MAX).contains(&vlan) {
        return Err(HostError::InvalidArgument(format!(
            "VLAN {vlan} fuori range NetLab ({VLAN_MIN}–{VLAN_MAX})"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_sequentially_and_releases() {
        let mut pool = VlanPool::new();
        assert_eq!(pool.allocate_for_link("a").unwrap(), 100);
        assert_eq!(pool.allocate_for_link("b").unwrap(), 101);
        assert_eq!(pool.release_link("a"), Some(100));
        assert_eq!(pool.allocate_for_link("c").unwrap(), 100);
    }

    #[test]
    fn idempotent_same_link_id() {
        let mut pool = VlanPool::new();
        let v1 = pool.allocate_for_link("link-x").unwrap();
        let v2 = pool.allocate_for_link("link-x").unwrap();
        assert_eq!(v1, v2);
        assert_eq!(pool.allocated_count(), 1);
    }

    #[test]
    fn exhaustion() {
        let mut pool = VlanPool::new();
        for i in 0..pool.capacity() {
            pool.allocate_for_link(&format!("l{i}")).unwrap();
        }
        let err = pool.allocate_for_link("overflow").unwrap_err();
        assert_eq!(err.code(), "vlan_pool_exhausted");
    }
}
