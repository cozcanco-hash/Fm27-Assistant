//! The on-disk AFE/FMF container used by the genuine FM27 Java fixture.
//! This is a file codec, with no native game or memory access.
use crate::{Error, Result};
use ctr::cipher::{KeyIvInit, StreamCipher};
use std::io::{Cursor, Read};

pub(crate) const MAX_FILE: usize = 4 * 1024 * 1024;
const MAX_INDEX: usize = 256 * 1024;
const HEADER: usize = 26;
const AFE: &[u8] = b"\x02\x01afe.\x08\0\0";
const FMF: &[u8] = b"\x02\x01fmf.\x08\0\0";
type AesCtr = ctr::Ctr128BE<aes::Aes128>;

fn invalid() -> Error {
    Error::Invalid(
        "Bu dosya desteklenen FM27 taktik arşivi değil veya dosya sınırlarını aşıyor.".into(),
    )
}
fn u64_at(bytes: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(
        bytes
            .get(at..at + 8)
            .ok_or_else(invalid)?
            .try_into()
            .map_err(|_| invalid())?,
    ))
}
fn decompress(bytes: &[u8], limit: usize, expected: Option<usize>) -> Result<Vec<u8>> {
    let decoder = zstd::stream::read::Decoder::new(Cursor::new(bytes)).map_err(|_| invalid())?;
    let mut result = Vec::new();
    decoder
        .take((limit + 1) as u64)
        .read_to_end(&mut result)
        .map_err(|_| invalid())?;
    if result.len() > limit || expected.is_some_and(|n| n != result.len()) {
        return Err(invalid());
    }
    Ok(result)
}

struct Entry {
    extension: String,
    fields: usize,
    start: usize,
    end: usize,
    raw: usize,
}
struct Index<'a> {
    bytes: &'a [u8],
    at: usize,
    entries: Vec<Entry>,
    data_end: usize,
    nodes: usize,
}
impl Index<'_> {
    fn word(&mut self) -> Result<u32> {
        let value = u32::from_le_bytes(
            self.bytes
                .get(self.at..self.at + 4)
                .ok_or_else(invalid)?
                .try_into()
                .map_err(|_| invalid())?,
        );
        self.at += 4;
        Ok(value)
    }
    fn count(&mut self) -> Result<usize> {
        let count = self.word()? as usize;
        self.nodes = self
            .nodes
            .checked_add(count)
            .filter(|n| *n <= 64)
            .ok_or_else(invalid)?;
        Ok(count)
    }
    fn string(&mut self) -> Result<String> {
        let count = self.word()? as usize;
        if count > 1024 {
            return Err(invalid());
        }
        let value = std::str::from_utf8(
            self.bytes
                .get(self.at..self.at + count)
                .ok_or_else(invalid)?,
        )
        .map_err(|_| invalid())?;
        if value.chars().any(char::is_control) || value.contains(['/', '\\']) {
            return Err(invalid());
        }
        self.at += count;
        Ok(value.into())
    }
    fn directory(&mut self, depth: usize) -> Result<()> {
        if depth > 4 {
            return Err(invalid());
        }
        for _ in 0..self.count()? {
            self.string()?;
            let extension = self.string()?;
            let fields = self.at;
            let offset = usize::try_from(u64_at(self.bytes, fields)?).map_err(|_| invalid())?;
            let stored = usize::try_from(u64_at(self.bytes, fields + 8)?).map_err(|_| invalid())?;
            let raw = usize::try_from(u64_at(self.bytes, fields + 16)?).map_err(|_| invalid())?;
            let start = HEADER.checked_add(offset).ok_or_else(invalid)?;
            let end = start
                .checked_add(stored)
                .filter(|n| *n <= self.data_end)
                .ok_or_else(invalid)?;
            if stored == 0
                || raw > MAX_FILE
                || self.entries.iter().any(|e| start < e.end && e.start < end)
            {
                return Err(invalid());
            }
            self.at = self
                .at
                .checked_add(40)
                .filter(|n| *n <= self.bytes.len())
                .ok_or_else(invalid)?;
            self.entries.push(Entry {
                extension,
                fields,
                start,
                end,
                raw,
            });
        }
        for _ in 0..self.count()? {
            self.string()?;
            self.directory(depth + 1)?;
        }
        Ok(())
    }
}

pub(crate) struct Archive<'a> {
    bytes: &'a [u8],
    index_at: usize,
    index: Vec<u8>,
    entries: Vec<Entry>,
    tactic: usize,
}
impl<'a> Archive<'a> {
    pub(crate) fn read(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > MAX_FILE || bytes.len() < HEADER || !bytes.starts_with(AFE) {
            return Err(invalid());
        }
        let index_at = usize::try_from(u64_at(bytes, 9)?)
            .ok()
            .and_then(|n| n.checked_add(9))
            .filter(|n| *n >= HEADER && *n <= bytes.len().saturating_sub(FMF.len()))
            .ok_or_else(invalid)?;
        if bytes.get(index_at..index_at + FMF.len()) != Some(FMF) {
            return Err(invalid());
        }
        let index = decompress(&bytes[index_at + FMF.len()..], MAX_INDEX, None)?;
        let mut cursor = Index {
            bytes: &index,
            at: 0,
            entries: Vec::new(),
            data_end: index_at,
            nodes: 0,
        };
        cursor.string()?;
        cursor.directory(0)?;
        if cursor.at != index.len() {
            return Err(invalid());
        }
        let entries = cursor.entries;
        let mut tactics = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.extension.eq_ignore_ascii_case(".tac"));
        let tactic = tactics.next().map(|(i, _)| i).ok_or_else(invalid)?;
        if tactics.next().is_some() {
            return Err(invalid());
        }
        Ok(Self {
            bytes,
            index_at,
            index,
            entries,
            tactic,
        })
    }
    pub(crate) fn tactic_bytes(&self) -> Result<Vec<u8>> {
        let entry = &self.entries[self.tactic];
        let stored = self.bytes.get(entry.start..entry.end).ok_or_else(invalid)?;
        if stored.len() < 41 || stored.get(..8) != Some(&[16, 0, 0, 0, 16, 0, 0, 0]) {
            return Err(invalid());
        }
        let mut compressed = stored[40..].to_vec();
        AesCtr::new_from_slices(&stored[8..24], &stored[24..40])
            .map_err(|_| invalid())?
            .apply_keystream(&mut compressed);
        decompress(&compressed, MAX_FILE, Some(entry.raw))
    }
    /// Replaces only the .tac resource. Every other stored resource, every
    /// timestamp, and unrecognized container/header data is preserved verbatim.
    pub(crate) fn replace_tactic(&self, tactic: &[u8]) -> Result<Vec<u8>> {
        if tactic.len() > MAX_FILE {
            return Err(invalid());
        }
        let mut compressed =
            zstd::stream::encode_all(Cursor::new(tactic), 3).map_err(|_| invalid())?;
        let mut material = [0u8; 32];
        getrandom::fill(&mut material)
            .map_err(|_| Error::Invalid("Taktik arşivi anahtarı hazırlanamadı.".into()))?;
        AesCtr::new_from_slices(&material[..16], &material[16..])
            .map_err(|_| invalid())?
            .apply_keystream(&mut compressed);
        let mut stored = vec![16, 0, 0, 0, 16, 0, 0, 0];
        stored.extend_from_slice(&material);
        stored.extend_from_slice(&compressed);
        let old = &self.entries[self.tactic];
        let index_at = self
            .index_at
            .checked_sub(old.end - old.start)
            .and_then(|n| n.checked_add(stored.len()))
            .ok_or_else(invalid)?;
        if index_at > MAX_FILE {
            return Err(invalid());
        }
        let mut index = self.index.clone();
        for (i, entry) in self.entries.iter().enumerate() {
            let start = if entry.start >= old.end {
                entry.start - (old.end - old.start) + stored.len()
            } else {
                entry.start
            };
            index[entry.fields..entry.fields + 8]
                .copy_from_slice(&((start - HEADER) as u64).to_le_bytes());
            if i == self.tactic {
                index[entry.fields + 8..entry.fields + 16]
                    .copy_from_slice(&(stored.len() as u64).to_le_bytes());
                index[entry.fields + 16..entry.fields + 24]
                    .copy_from_slice(&(tactic.len() as u64).to_le_bytes());
            }
        }
        let compressed_index =
            zstd::stream::encode_all(Cursor::new(&index), 3).map_err(|_| invalid())?;
        let total = index_at + FMF.len() + compressed_index.len();
        if total > MAX_FILE {
            return Err(invalid());
        }
        let mut output = Vec::with_capacity(total);
        output.extend_from_slice(&self.bytes[..old.start]);
        output.extend_from_slice(&stored);
        output.extend_from_slice(&self.bytes[old.end..self.index_at]);
        output[9..17].copy_from_slice(&((index_at - 9) as u64).to_le_bytes());
        output.extend_from_slice(FMF);
        output.extend_from_slice(&compressed_index);
        let actual = Self::read_output(&output)?;
        if actual != tactic {
            return Err(invalid());
        }
        Ok(output)
    }
    fn read_output(bytes: &[u8]) -> Result<Vec<u8>> {
        Archive::read(bytes)?.tactic_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repacking_changes_only_the_tactic_resource_and_its_index_bounds() {
        let archive = Archive::read(crate::tactic_files::BUILTIN).unwrap();
        let mut raw = archive.tactic_bytes().unwrap();
        assert_eq!(raw.len(), 1843);
        assert_eq!(archive.entries.len(), 3);
        raw[38] = 5; // Genuine fixture: four-byte name, settings+2 mentality.
        let output = archive.replace_tactic(&raw).unwrap();
        let actual = Archive::read(&output).unwrap();
        assert_eq!(actual.tactic_bytes().unwrap(), raw);
        for (before, after) in archive.entries.iter().zip(&actual.entries) {
            assert_eq!(before.extension, after.extension);
            if before.extension != ".tac" {
                assert_eq!(before.raw, after.raw);
                assert_eq!(
                    &archive.bytes[before.start..before.end],
                    &actual.bytes[after.start..after.end]
                );
            }
            assert_eq!(
                &archive.index[before.fields + 24..before.fields + 40],
                &actual.index[after.fields + 24..after.fields + 40]
            );
        }
        assert_eq!(&archive.bytes[..9], &actual.bytes[..9]);
        assert_eq!(&archive.bytes[17..26], &actual.bytes[17..26]);
    }
}
