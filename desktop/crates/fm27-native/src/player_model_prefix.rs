//! Mandatory upstream proof for the closed normal Player model routes.
//! Source: fm27-morale-write-20261108/NORMAL-SETTER-PREFIX.md.
//! This observes the actual provider and proves generic handlers' applicability;
//! it never invokes a handler that can mutate a model as an admission probe.
use crate::{engine_queue::EngineScope, native_access::NativeAccess};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    AttributeData,
    Fallback,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Witness {
    base: u64,
    provider: u64,
    property: u32,
    route: Route,
}
impl Witness {
    /// Public player identity must be shared by independently inspected fields
    /// (in particular the CA/PA companion pair). The property and route remain
    /// part of the full witness equality used for same-field sample stability.
    pub(crate) fn provider_identity_digest(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"fm27-normal-player-model-provider/v1");
        hash.update(self.base.to_le_bytes());
        hash.update(self.provider.to_le_bytes());
        hash.finalize().into()
    }
}
fn add(a: u64, b: u64) -> Result<u64, String> {
    a.checked_add(b)
        .ok_or_else(|| "Player model prefix address overflow".into())
}
fn route_matches(property: u32, route: Route) -> bool {
    property != 0x5069626c
        && match route {
            Route::AttributeData => property >> 16 == 0x5044,
            Route::Fallback => property >> 16 != 0x5044,
        }
}
pub(crate) fn proofs(scope: &mut EngineScope) -> Result<(), String> {
    let base = scope.base();
    for (rva, len, sha) in [
        (
            0x1f9f69c,
            8,
            "2f6110664dbd16b514a0c2c7c8326932a36e85d2f15b91e57ca76efd2c7a625a",
        ),
        (
            0x1f9ee04,
            1992,
            "02cf2c7ea7a4923bcfdaeb9d34cf17ad4debb2e341844640084368c96ca0517f",
        ),
        (
            0x1562f74,
            1876,
            "48b5cce22ae90e4f705ee86a8f546e253c3dd81f3e6eedbe867e9d94cdc99f94",
        ),
        (
            0x14ff2b0,
            424,
            "1afd685cfb6d1d2730e4f8ce4ab0e12a5903cdca70bfd118a7421a3ab05ebb30",
        ),
        (
            0x14e8cac,
            1920,
            "8cd55d26727899d9768b94ff2ab285f188641a6be3d0e8bc534d46512d41e43c",
        ),
    ] {
        let at = add(base, rva)?;
        let memory = scope.memory();
        memory.executable(at, len)?;
        if format!("{:x}", Sha256::digest(memory.bytes(at, len)?)) != sha {
            return Err("Normal player model prefix source bytes changed".into());
        }
    }
    Ok(())
}
/// `property` comes only from the closed caller's registry. AttributeData is
/// additionally decoded by its existing per-attribute handler/offset proof.
/// Fallback admits only non-PD fields with a pure zero PM-property lookup.
pub(crate) fn observe(
    memory: &mut NativeAccess,
    base: u64,
    property: u32,
    route: Route,
) -> Result<Witness, String> {
    if !route_matches(property, route) {
        return Err("Player model property does not have its fixed admitted prefix route".into());
    }
    let provider = memory.u64(add(base, 0x56d2d08)?)?;
    let vptr = add(base, 0x55def88)?;
    if provider == 0
        || !provider.is_multiple_of(8)
        || memory.u64(provider)? != vptr
        || memory.u64(vptr - 16)? != 0
        || memory.u64(vptr - 8)? != add(base, 0x55df338)?
        || memory.u64(add(vptr, 0x38)?)? != add(base, 0x1f9f69c)?
        || memory.u64(add(vptr, 0x358)?)? != add(base, 0x1f9ee04)?
    {
        return Err("Actual normal player model provider/class/method changed".into());
    }
    if route == Route::Fallback {
        let lookup: unsafe extern "C" fn(u32) -> u64 =
            unsafe { std::mem::transmute(add(base, 0x14e8cac)? as usize) };
        if unsafe { lookup(property) } != 0 {
            return Err(
                "Normal player property would enter a generic bitset mutation route".into(),
            );
        }
    }
    Ok(Witness {
        base,
        provider,
        property,
        route,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_attribute_route_is_not_blanket_generic_rejection() {
        assert!(route_matches(0x50446163, Route::AttributeData));
        assert!(!route_matches(0x50446163, Route::Fallback));
        for property in [
            0x50434142, 0x50504142, 0x50666974, 0x506d6f72, 0x506a6164, 0x50686573,
        ] {
            assert!(route_matches(property, Route::Fallback));
            assert!(!route_matches(property, Route::AttributeData));
        }
        assert!(!route_matches(0x5069626c, Route::Fallback));
    }
    #[test]
    fn provider_replacement_or_property_route_changes_revoke_the_sample() {
        let a = Witness {
            base: 0x100000000,
            provider: 0x200000000,
            property: 0x50434142,
            route: Route::Fallback,
        };
        let mut b = a.clone();
        b.provider += 8;
        assert_ne!(a.provider_identity_digest(), b.provider_identity_digest());
        assert_ne!(a, b);
        b = a.clone();
        b.base += 0x1000;
        assert_ne!(a.provider_identity_digest(), b.provider_identity_digest());
        assert_ne!(a, b);
        b = a.clone();
        b.property = 0x50504142;
        assert_eq!(a.provider_identity_digest(), b.provider_identity_digest());
        assert_ne!(a, b);
        b = a.clone();
        b.route = Route::AttributeData;
        assert_eq!(a.provider_identity_digest(), b.provider_identity_digest());
        assert_ne!(a, b);
    }
    #[test]
    fn ability_companion_fields_share_provider_identity_but_not_property_witnesses() {
        let ca = Witness {
            base: 0x100000000,
            provider: 0x200000000,
            property: 0x50434142,
            route: Route::Fallback,
        };
        let pa = Witness {
            property: 0x50504142,
            ..ca.clone()
        };
        assert!(route_matches(ca.property, ca.route));
        assert!(route_matches(pa.property, pa.route));
        assert_eq!(ca.provider_identity_digest(), pa.provider_identity_digest());
        assert_ne!(ca, pa);
    }
}
