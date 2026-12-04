//! Callback-local fixed-code and pinned __TEXT literal copies. Only actual
//! non-writable mappings are shared inside one EngineScope/reader; mutable
//! data, initialized globals and owning headers are never cached here.
//! This source set is not by itself a channel/lifetime/dispatch capability.
use crate::{
    engine_queue::FrameIdentity,
    native_access::{add, NativeAccess},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, marker::PhantomData, rc::Rc, sync::OnceLock};

const IMAGE: &str = "180ec7c132b60f7e4129aee1a3f6e4aaf86f72b3b7ff3fb3a685bdb26e2dff6c";
const MAX_CHUNKS: usize = 512;
const MAX_CODE_BYTES: usize = 320 * 1024;
// Compiled SOURCE metadata may cover alternative lanes. It is never copied
// wholesale into a callback: the unchanged320KiB actual-copy cap below and
// original512KiB reader budget still apply to the union that actually runs.
const MAX_CATALOG_BYTES: usize = 512 * 1024;
const MAX_CHUNK: usize = 32 * 1024;
const MAX_REQUEST: usize = 128 * 1024;
const MAX_TEXT_LITERAL_BYTES: usize = 16 * 1024;
const MAX_TEXT_LITERAL_SPANS: usize = 256;
// Exact pinned Mach-O __TEXT extent, not a user-supplied memory range.
const TEXT_END: u64 = 0x54b0000;
const DATA_CONST_END: u64 = 0x56a4000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Catalog {
    schema: String,
    native_image_sha256: String,
    source_facts_sha256: String,
    total_bytes: usize,
    chunks: Vec<Chunk>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chunk {
    relative: u64,
    size: usize,
    sha256: String,
}
fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
impl Catalog {
    fn validate(&self) -> Result<(), String> {
        if self.schema != "fm27-tactic-callback-code/v1"
            || self.native_image_sha256 != IMAGE
            || !digest(&self.source_facts_sha256)
            || self.chunks.is_empty()
            || self.chunks.len() > MAX_CHUNKS
            || self.total_bytes > MAX_CATALOG_BYTES
        {
            return Err("The compiled callback-local tactic code catalogue is invalid".into());
        }
        let mut previous_end = 0u64;
        let mut total = 0usize;
        for row in &self.chunks {
            if row.relative < previous_end
                || row.size == 0
                || row.size > MAX_CHUNK
                || !digest(&row.sha256)
            {
                return Err(
                    "The fixed tactic code catalogue overlaps or exceeds a bounded read".into(),
                );
            }
            previous_end = row
                .relative
                .checked_add(row.size as u64)
                .ok_or("Tactic code extent overflow")?;
            total = total
                .checked_add(row.size)
                .ok_or("Tactic code size overflow")?;
        }
        if total != self.total_bytes {
            return Err("The fixed tactic code catalogue size differs".into());
        }
        Ok(())
    }
    fn coverage(&self, relative: u64, size: usize) -> Result<Vec<usize>, String> {
        if size == 0 || size > MAX_REQUEST {
            return Err("Unsupported fixed tactic code span".into());
        }
        let end = relative
            .checked_add(size as u64)
            .ok_or("Tactic code span overflow")?;
        let mut cursor = relative;
        let mut indices = Vec::new();
        for (index, row) in self.chunks.iter().enumerate() {
            let stop = row.relative + row.size as u64;
            if stop <= cursor {
                continue;
            }
            if row.relative > cursor {
                break;
            }
            indices.push(index);
            cursor = stop.min(end);
            if cursor == end {
                return Ok(indices);
            }
        }
        Err("The requested tactic code span has no complete compiled source coverage".into())
    }
}
fn catalog() -> Result<&'static Catalog, String> {
    static VALUE: OnceLock<Result<Catalog, String>> = OnceLock::new();
    VALUE
        .get_or_init(|| {
            const JSON: &str = include_str!("tactic_code_profile.json");
            if JSON.len() > 128 * 1024 {
                return Err("The tactic source catalogue exceeds its compiled bound".into());
            }
            let parsed: Catalog = serde_json::from_str(JSON)
                .map_err(|_| "Invalid compiled tactic code catalogue".to_owned())?;
            parsed.validate()?;
            Ok(parsed)
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// No Clone/serde/Send/Sync. NativeAccess binds this only once to its actual
/// EngineScope. A new readback callback always starts with an empty cache.
pub(crate) struct CodeCopies {
    frame: FrameIdentity,
    base: u64,
    copies: BTreeMap<usize, Vec<u8>>,
    copied_bytes: usize,
    literals: BTreeMap<(u64, usize), Vec<u8>>,
    literal_bytes: usize,
    poisoned: bool,
    _local: PhantomData<Rc<()>>,
}
impl CodeCopies {
    pub(crate) fn new(frame: FrameIdentity, base: u64) -> Self {
        Self {
            frame,
            base,
            copies: BTreeMap::new(),
            copied_bytes: 0,
            literals: BTreeMap::new(),
            literal_bytes: 0,
            poisoned: false,
            _local: PhantomData,
        }
    }
    /// Compiler-owned selectors, bit/hash tables and property/default rows in
    /// the pinned __TEXT. Each consumer still compares the actual bytes with
    /// its closed expected source value. A writable mapping is rejected before
    /// its first copy; a new callback always starts empty. No live table span,
    /// pointer, initialized guard, locale, pool or source/H value uses this path.
    pub(crate) fn text_literal(
        &mut self,
        memory: &mut NativeAccess,
        frame: FrameIdentity,
        base: u64,
        relative: u64,
        size: usize,
    ) -> Result<Vec<u8>, String> {
        memory.check()?;
        if self.poisoned
            || self.frame != frame
            || self.base != base
            || size == 0
            || size > 1024
            || relative
                .checked_add(size as u64)
                .is_none_or(|end| end > TEXT_END)
        {
            return Err("The pinned literal belongs to another or invalid native frame".into());
        }
        let key = (relative, size);
        if let Some(value) = self.literals.get(&key) {
            return Ok(value.clone());
        }
        let total = self
            .literal_bytes
            .checked_add(size)
            .filter(|bytes| *bytes <= MAX_TEXT_LITERAL_BYTES)
            .ok_or("The fixed __TEXT literal copies exceed their finite bound")?;
        if self.literals.len() >= MAX_TEXT_LITERAL_SPANS {
            return Err("Too many fixed __TEXT literal spans".into());
        }
        let result = (|| {
            let address = add(base, relative)?;
            memory.executable(address, size)?; // READ|EXECUTE, explicitly no WRITE.
            memory.bytes(address, size)
        })();
        match result {
            Ok(value) => {
                self.literal_bytes = total;
                self.literals.insert(key, value.clone());
                Ok(value)
            }
            Err(error) => {
                self.poisoned = true;
                Err(error)
            }
        }
    }
    pub(crate) fn relocated_word(
        &mut self,
        memory: &mut NativeAccess,
        frame: FrameIdentity,
        base: u64,
        relative: u64,
    ) -> Result<u64, String> {
        memory.check()?;
        if self.poisoned
            || self.frame != frame
            || self.base != base
            || !relative.is_multiple_of(8)
            || relative < TEXT_END
            || relative
                .checked_add(8)
                .is_none_or(|end| end > DATA_CONST_END)
        {
            return Err("The relocated constant belongs to another or invalid frame".into());
        }
        let key = (relative, 8);
        if let Some(value) = self.literals.get(&key) {
            return Ok(u64::from_le_bytes(
                value
                    .as_slice()
                    .try_into()
                    .map_err(|_| "A cached relocated word changed width")?,
            ));
        }
        let address = add(base, relative)?;
        let immutable = memory.immutable_mapping(address, 8)?;
        let raw = memory.bytes(address, 8)?;
        let value = u64::from_le_bytes(
            raw.as_slice()
                .try_into()
                .map_err(|_| "A relocated source word changed width")?,
        );
        if immutable {
            let total = self
                .literal_bytes
                .checked_add(8)
                .filter(|bytes| *bytes <= MAX_TEXT_LITERAL_BYTES)
                .ok_or("The fixed immutable literal copies exceed their finite bound")?;
            if self.literals.len() >= MAX_TEXT_LITERAL_SPANS {
                return Err("Too many fixed immutable literal spans".into());
            }
            self.literal_bytes = total;
            self.literals.insert(key, raw);
        }
        Ok(value)
    }
    pub(crate) fn verify(
        &mut self,
        memory: &mut NativeAccess,
        frame: FrameIdentity,
        base: u64,
        relative: u64,
        size: usize,
        expected: &str,
    ) -> Result<(), String> {
        memory.check()?;
        if self.poisoned || self.frame != frame || self.base != base || !digest(expected) {
            return Err(
                "The tactic code copy belongs to a different or failed native callback".into(),
            );
        }
        let result = self.verify_current(memory, relative, size, expected);
        if result.is_err() {
            self.poisoned = true;
        }
        result
    }
    fn verify_current(
        &mut self,
        memory: &mut NativeAccess,
        relative: u64,
        size: usize,
        expected: &str,
    ) -> Result<(), String> {
        let catalog = catalog()?;
        let rows = catalog.coverage(relative, size)?;
        let end = relative + size as u64;
        let mut hasher = Sha256::new();
        for index in rows {
            let row = &catalog.chunks[index];
            if let std::collections::btree_map::Entry::Vacant(entry) = self.copies.entry(index) {
                let copied = self
                    .copied_bytes
                    .checked_add(row.size)
                    .filter(|size| *size <= MAX_CODE_BYTES)
                    .ok_or("This callback's actual native code copies exceed320KiB")?;
                let address = add(self.base, row.relative)?;
                // executable() requires READ|EXECUTE and explicitly rejects
                // WRITE. bytes() charges the original reader's bounded copy
                // count/checks/deadline; neither operation resets admission.
                memory.executable(address, row.size)?;
                let actual = memory.bytes(address, row.size)?;
                if format!("{:x}", Sha256::digest(&actual)) != row.sha256 {
                    return Err("The complete fixed tactic implementation changed".into());
                }
                entry.insert(actual);
                self.copied_bytes = copied;
            }
            let actual = self
                .copies
                .get(&index)
                .ok_or("Missing verified tactic code copy")?;
            let from = relative.max(row.relative) - row.relative;
            let to = end.min(row.relative + row.size as u64) - row.relative;
            hasher.update(&actual[from as usize..to as usize]);
        }
        if format!("{:x}", hasher.finalize()) != expected {
            return Err(
                "The requested fixed tactic implementation differs from its complete source copy"
                    .into(),
            );
        }
        memory.check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiled_code_set_is_complete_bounded_nonoverlapping_and_excludes_mutable_table() {
        let catalog = catalog().unwrap();
        assert!(catalog.total_bytes <= MAX_CATALOG_BYTES);
        assert!(catalog.coverage(0x508124, 60240).unwrap().len() >= 2);
        assert!(catalog.coverage(0x53ffb00, 160).is_err());
        for (relative, size) in [(0x1f4a618, 7916), (0x12d85e8, 944), (0x4403bb0, 56)] {
            assert!(catalog.coverage(relative, size).is_ok());
        }
        assert!(catalog.coverage(u64::MAX, 8).is_err());
        assert!(catalog.coverage(0x508124, MAX_REQUEST + 1).is_err());
    }
}
