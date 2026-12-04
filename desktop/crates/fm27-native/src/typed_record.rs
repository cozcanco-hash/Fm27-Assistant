//! Bounded closed Dictionary<UInt32,TypedValue> structure observation.
//! Reuses the actual decoded DynamicReference/Record shape, exact Entry ABI,
//! default comparer and full bucket coverage. Unknown payloads are not followed.
//! This does not grant source/pool lifetime: callers must retain and recheck
//! their actual binding root/DataKey/wrapper/list/field guards before and after
//! copying values, and never Dispose a borrowed wrapper.
use super::*;

// Closed UInt32/TypedValue Dictionary Entry layout corroborated by the full
// setter36f138c (unboxed stride24) and actual boxed FieldInfo metadata.
struct EntryLayout {
    bytes: usize,
    fields: [(&'static str, &'static str, usize); 4],
}
const ENTRY_LAYOUT: EntryLayout = EntryLayout {
    bytes: 24,
    fields: [
        ("hashCode", "System.Int32", 16),
        ("next", "System.Int32", 20),
        ("key", "System.UInt32", 24),
        ("value", "SI.Core.TypedValue", 32),
    ],
};
pub(super) fn validate_entry_layout(
    bytes: usize,
    stride: i32,
    fields: &[(&str, &str, usize)],
) -> Result<(), String> {
    if bytes != ENTRY_LAYOUT.bytes
        || usize::try_from(stride).ok() != Some(ENTRY_LAYOUT.bytes)
        || fields.len() != ENTRY_LAYOUT.fields.len()
        || fields
            .iter()
            .zip(ENTRY_LAYOUT.fields)
            .any(|(actual, expected)| {
                actual.0 != expected.0
                    || normalized_type(actual.1) != normalized_type(expected.1)
                    || actual.2 != expected.2
            })
    {
        return Err("The actual closed financial Entry metadata layout changed".into());
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EntryShape {
    pub(super) hash: i32,
    pub(super) next: i32,
    pub(super) key: u32,
}
pub(super) struct DictionaryShape {
    pub(super) dictionary: P,
    pub(super) version: i32,
    pub(super) entries: P,
    pub(super) buckets: P,
    pub(super) capacity: usize,
    pub(super) structure: Vec<EntryShape>,
}

pub(super) fn unsigned(
    runtime: &mut MainRuntime,
    object: P,
    expected: &str,
) -> Result<u64, String> {
    if runtime.class_name(runtime.object_class(object)) != expected {
        return Err("A financial primitive changed its exact managed type".into());
    }
    runtime
        .value(object)
        .as_u64()
        .ok_or_else(|| "A financial unsigned primitive is invalid".into())
}

pub(super) fn integer(runtime: &mut MainRuntime, object: P, name: &str) -> Result<i32, String> {
    let boxed = runtime.field(object, name)?;
    if runtime.class_name(runtime.object_class(boxed)) != "System.Int32" {
        return Err("A financial collection generation field changed type".into());
    }
    runtime
        .value(boxed)
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| "Invalid financial collection generation".into())
}

pub(super) fn object_type(runtime: &MainRuntime, object: P, expected: &str) -> bool {
    let class = runtime.object_class(object);
    !class.is_null()
        && normalized_type(
            &runtime
                .runtime
                .type_name(unsafe { (runtime.runtime.api.class_type)(class) }),
        ) == normalized_type(expected)
}

pub(super) fn dictionary(
    runtime: &mut MainRuntime,
    typed_base: P,
    record: P,
    expected_keys: Option<&[u32]>,
) -> Result<DictionaryShape, String> {
    if runtime.class_name(runtime.object_class(record)) != "SI.Bindable.DynamicReference" {
        return Err("A managed record row is not the actual decoded DynamicReference".into());
    }
    let base = unsafe { (runtime.runtime.api.class_parent)(runtime.object_class(record)) };
    if runtime.class_name(base) != "SI.Core.Record" {
        return Err("DynamicReference no longer has its actual Record base".into());
    }
    let dictionary = unsafe { (runtime.runtime.api.class_parent)(base) };
    let name = runtime
        .runtime
        .type_name(unsafe { (runtime.runtime.api.class_type)(dictionary) });
    let count = usize::try_from(integer(runtime, record, "_count")?)
        .ok()
        .filter(|count| (1..=128).contains(count))
        .ok_or("The decoded record exceeds its finite active field bound")?;
    if normalized_type(&name)
        != normalized_type(
            "System.Collections.Generic.Dictionary<System.UInt32,SI.Core.TypedValue>",
        )
        || expected_keys.is_some_and(|keys| keys.len() != count)
        || integer(runtime, record, "_freeCount")? != 0
        || !runtime.field(record, "_comparer")?.is_null()
    {
        return Err(
            "Managed record record schema, count, free slots or default comparer changed".into(),
        );
    }
    let entries = runtime.field(record, "_entries")?;
    let entries_pin = runtime.retain_pinned(entries)?;
    let observed: Result<DictionaryShape, String> = (|| {
        let entries = runtime.object(entries_pin)?;
        let entry_array = runtime.object_class(entries);
        let declared = runtime
            .runtime
            .fields(dictionary)
            .into_iter()
            .find(|field| unsafe {
                text((runtime.runtime.api.field_name)(*field)) == "_entries"
                    && (runtime.runtime.api.field_flags)(*field) & 0x10 == 0
            })
            .ok_or("Actual closed Dictionary entry metadata is unavailable")?;
        let expected_array = unsafe {
            (runtime.runtime.api.class_from_type)((runtime.runtime.api.field_type)(declared))
        };
        // Array-only APIs require the actual array class first. A bad
        // field payload must never be interpreted as an Il2CppArray.
        if expected_array.is_null()
            || entry_array != expected_array
            || !runtime.class_name(entry_array).ends_with("[]")
        {
            return Err("Managed record entry storage is not its actual closed array type".into());
        }
        let entry_class = unsafe { (runtime.runtime.api.class_element)(entry_array) };
        let capacity = unsafe { (runtime.runtime.api.array_length)(entries) };
        if entry_class.is_null()
            || !unsafe { (runtime.runtime.api.class_value)(entry_class) }
            || !(count..=4096).contains(&capacity)
        {
            return Err(
                "Managed record entry array has an unsupported closed type, stride or capacity"
                    .into(),
            );
        }
        let mut observed = Vec::with_capacity(ENTRY_LAYOUT.fields.len());
        for (name, _, _) in ENTRY_LAYOUT.fields {
            let field = runtime
                .runtime
                .fields(entry_class)
                .into_iter()
                .find(|field| unsafe {
                    text((runtime.runtime.api.field_name)(*field)) == name
                        && (runtime.runtime.api.field_flags)(*field) & 0x10 == 0
                })
                .ok_or("The managed record Entry member metadata is unavailable")?;
            let kind = runtime
                .runtime
                .type_name(unsafe { (runtime.runtime.api.field_type)(field) });
            observed.push((name, kind, unsafe {
                (runtime.runtime.api.field_offset)(field)
            }));
        }
        let descriptor: Vec<_> = observed
            .iter()
            .map(|(name, kind, offset)| (*name, kind.as_str(), *offset))
            .collect();
        validate_entry_layout(
            runtime.value_size(entry_class)?,
            unsafe { (runtime.runtime.api.array_element_size)(entry_array) },
            &descriptor,
        )?;
        let buckets = runtime.field(record, "_buckets")?;
        let bucket_pin = runtime.retain_pinned(buckets)?;
        let checked: Result<DictionaryShape, String> = (|| {
            let buckets = runtime.object(bucket_pin)?;
            if !object_type(runtime, buckets, "System.Int32[]")
                || unsafe { (runtime.runtime.api.array_length)(buckets) } != capacity
                || unsafe {
                    (runtime.runtime.api.array_element_size)(runtime.object_class(buckets))
                } != 4
            {
                return Err("Managed record hash buckets changed type or bounded capacity".into());
            }
            let mut structure = Vec::with_capacity(count);
            let mut keys = BTreeSet::new();
            for index in 0..count {
                let entry = runtime.runtime.array_item(entries, index)?;
                let entry_pin = runtime.retain_pinned(entry)?;
                let copied: Result<EntryShape, String> = (|| {
                    let entry = runtime.object(entry_pin)?;
                    let hash = integer(runtime, entry, "hashCode")?;
                    let next = integer(runtime, entry, "next")?;
                    let key = runtime.field(entry, "key")?;
                    let key = u32::try_from(unsigned(runtime, key, "System.UInt32")?)
                        .map_err(|_| "Invalid managed record key")?;
                    let value = runtime.field(entry, "value")?;
                    if hash < 0
                        || next < -1
                        || next >= count as i32
                        || value.is_null()
                        || !runtime.derives_from(value, typed_base)?
                        || expected_keys.is_some_and(|keys| !keys.contains(&key))
                        || !keys.insert(key)
                    {
                        return Err(
                                "Managed record active entry keys, chain or value type are inconsistent"
                                    .into(),
                            );
                    }
                    Ok(EntryShape { hash, next, key })
                })();
                runtime.release(entry_pin)?;
                structure.push(copied?);
            }
            if keys.len() != count {
                return Err("The complete managed record key set changed".into());
            }
            let mut visited = BTreeSet::new();
            for bucket in 0..capacity {
                let head = runtime.runtime.array_item(buckets, bucket)?;
                if runtime.class_name(runtime.object_class(head)) != "System.Int32" {
                    return Err("Managed record bucket storage changed type".into());
                }
                let head = runtime
                    .value(head)
                    .as_i64()
                    .ok_or("Invalid managed record bucket head")?;
                if !(0..=count as i64).contains(&head) {
                    return Err("Managed record bucket points outside active entries".into());
                }
                let mut at = head as i32 - 1;
                while at >= 0 {
                    let index = at as usize;
                    if !visited.insert(index) {
                        return Err("Managed record hash chain is cyclic or shared".into());
                    }
                    let entry = structure
                        .get(index)
                        .ok_or("Managed record chain exceeds its active entry bound")?;
                    if entry.hash as usize % capacity != bucket {
                        return Err("Managed record hash chain belongs to another bucket".into());
                    }
                    at = entry.next;
                }
            }
            if visited.len() != count {
                return Err("Managed record hash buckets do not cover the complete record".into());
            }
            let version = integer(runtime, record, "_version")?;
            Ok(DictionaryShape {
                dictionary,
                version,
                entries,
                buckets,
                capacity,
                structure,
            })
        })();
        runtime.release(bucket_pin)?;
        checked
    })();
    runtime.release(entries_pin)?;
    observed
}

pub(super) fn primitive_enum(
    runtime: &mut MainRuntime,
    object: P,
    expected: &str,
    storage: &str,
) -> Result<u64, String> {
    if !object_type(runtime, object, expected) {
        return Err("A financial enum changed its exact managed type".into());
    }
    let pin = runtime.retain_pinned(object)?;
    let copied = (|| {
        let object = runtime.object(pin)?;
        let value = runtime.field(object, "value__")?;
        unsigned(runtime, value, storage)
    })();
    runtime.release(pin)?;
    copied
}

pub(super) fn numeric(
    runtime: &mut MainRuntime,
    value: P,
    allow_unsigned: bool,
) -> Result<Value, String> {
    if runtime.class_name(runtime.object_class(value)) != "SI.Core.NumericTypedValue" {
        return Err("The numeric carrier is not an actual NumericTypedValue".into());
    }
    let numeric = runtime.field(value, "m_value")?;
    let numeric_pin = runtime.retain_pinned(numeric)?;
    let copied: Result<Value, String> = (|| {
        let numeric = runtime.object(numeric_pin)?;
        if !object_type(runtime, numeric, "SI.Core.DynamicNumber") {
            return Err("Financial numeric storage changed actual type".into());
        }
        let kind = runtime.field(numeric, "<Kind>k__BackingField")?;
        let kind = primitive_enum(
            runtime,
            kind,
            "SI.Core.DynamicNumber.NumberKind",
            "System.Byte",
        )?;
        let (member, expected) = match kind {
            0 => ("SignedWhole", "System.Int64"),
            1 if allow_unsigned => ("UnsignedWhole", "System.UInt64"),
            _ => return Err("Financial integer has an unsupported numeric kind".into()),
        };
        let union = runtime.field(numeric, "m_value")?;
        let union_pin = runtime.retain_pinned(union)?;
        let copied: Result<Value, String> = (|| {
            let union = runtime.object(union_pin)?;
            if !object_type(runtime, union, "SI.Core.DynamicNumber.Union") {
                return Err("Financial numeric union changed type".into());
            }
            let number = runtime.field(union, member)?;
            if runtime.class_name(runtime.object_class(number)) != expected {
                return Err("Financial integer storage changed exact type".into());
            }
            Ok(runtime.value(number))
        })();
        runtime.release(union_pin)?;
        copied
    })();
    runtime.release(numeric_pin)?;
    copied
}
