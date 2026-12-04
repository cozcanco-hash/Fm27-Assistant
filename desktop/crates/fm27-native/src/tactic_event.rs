//! Fixed normal instruction event preparation. This is not a public event bridge.
//! `DispatchAdmission` is minted only from the private non-noop engine-frame
//! plan after complete source, projection, inverse and owner checks. The closed
//! coordinator is connected through the trusted durable host journal.
use super::{tactic_tempo::TempoChoice, *};
use crate::engine_queue::{EngineScope, FrameIdentity};
#[path = "tactic_native_record.rs"]
mod native_record;
pub(super) fn resources_unresolved() -> bool {
    native_record::unresolved()
}

const EVENT: u32 = 0x48767636; // EventFmxSetTacticTeamInstruction.
const INSTRUCTION_KEY: u32 = 0x756e6964; // unid, internally derived finite signed-byte selector.
const ORDINAL_KEY: u32 = 0x7074766c; // ptvl, native allowed-array ordinal.

/// No serde, Default, public fields or general constructor. Merely
/// observing an option, UI target or successful SendEvent never mints this.
pub(super) struct DispatchAdmission {
    frame: FrameIdentity,
    handler: u64,
    requested: TempoChoice,
    _private: (),
    _local: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl DispatchAdmission {
    fn from_verified_plan(
        scope: &mut EngineScope,
        plan: &super::tactic_tempo::VerifiedTempoPlan<'_>,
    ) -> Result<Self, String> {
        let (handler, requested) = plan.checked_target(scope)?;
        Ok(Self {
            frame: scope.frame_identity(),
            handler,
            requested,
            _private: (),
            _local: std::marker::PhantomData,
        })
    }
    fn check(
        &self,
        scope: &EngineScope,
        handler: u64,
        requested: TempoChoice,
    ) -> Result<(), String> {
        if self.frame != scope.frame_identity()
            || self.handler != handler
            || self.requested != requested
        {
            return Err(
                "Fixed Tempo submission does not match its exact callback/target/value admission"
                    .into(),
            );
        }
        Ok(())
    }
}

pub(super) enum FixedAttempt {
    Submitted,
    Unknown(String),
}
/// The only fixed normal setter boundary. A parsed payload and full fresh
///non-serializable engine proof are both required. No caller can supply an
///event or native receiver; persistence is confirmed only by later readback.
pub(super) fn submit_verified_plan(
    scope: &mut EngineScope,
    plan: &super::tactic_tempo::VerifiedTempoPlan<'_>,
    encoded: &EncodedTempoRecord,
) -> Result<FixedAttempt, String> {
    let mut record = native_record::NativeRecord::parse(scope, encoded)?;
    let attempted = record.with_scope(|scope, payload| {
        let admission = DispatchAdmission::from_verified_plan(scope, plan)?;
        payload.submit_once(scope, admission.handler, &admission)
    });
    let released = record.release();
    match (attempted, released) {
        (Ok(native_record::NativeSubmission::Submitted), Ok(())) => Ok(FixedAttempt::Submitted),
        (Ok(native_record::NativeSubmission::Unknown), _) => Ok(FixedAttempt::Unknown("The fixed native entry returned an uncertain outcome; only independent stored readback can confirm it".into())),
        (Ok(_), Err(error)) => Ok(FixedAttempt::Unknown(error)),
        (Err(error), _) => Err(error),
    }
}

pub(super) struct PreparedTempoEvent {
    handles: Vec<usize>,
    typed: Vec<usize>,
    data: usize,
    dispose: P,
    requested: TempoChoice,
}

/// Only the game's own serializer can create this closed, bounded engine
/// payload. It has no Deserialize, raw-byte constructor or wire projection.
#[derive(Clone)]
pub(super) struct EncodedTempoRecord {
    bytes: Vec<u8>,
    requested: TempoChoice,
}
impl EncodedTempoRecord {
    pub(super) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub(super) fn requested(&self) -> TempoChoice {
        self.requested
    }
}

fn exact_token(runtime: &MainRuntime, method: P, token: u32) -> Result<P, String> {
    if unsafe { (runtime.runtime.api.method_token)(method) } != token {
        return Err("The fixed normal tactic event API token changed".into());
    }
    Ok(method)
}

fn subsystem(runtime: &mut MainRuntime) -> Result<P, String> {
    let class = runtime.class("SI.Core.dll", "SI.Core.GameSubsystems")?;
    if !unsafe { (runtime.runtime.api.class_inited)(class) } {
        return Err("The ordinary game subsystems are not initialized".into());
    }
    let fields = runtime.runtime.fields(class);
    let mut matching = fields.into_iter().filter(|field| unsafe {
        text((runtime.runtime.api.field_name)(*field)) == "s_subsystems"
            && (runtime.runtime.api.field_flags)(*field) & 0x10 != 0
    });
    let field = matching
        .next()
        .ok_or("The game subsystem list is unavailable")?;
    if matching.next().is_some() {
        return Err("The game subsystem field is ambiguous".into());
    }
    let list = unsafe { (runtime.runtime.api.field_object)(field, ptr::null_mut()) };
    let count = runtime.field(list, "_size")?;
    let count = runtime.runtime.number(count)?;
    if count == 0 || count > 4096 {
        return Err("The initialized game subsystem list exceeds its bound".into());
    }
    let mut result = None;
    for index in 0..count as usize {
        let object = runtime.runtime.list_item(list, index)?;
        if runtime.class_name(runtime.object_class(object)) == "FM.GamePlugin.GameInteropSubsystem"
            && result.replace(object).is_some()
        {
            return Err("The ordinary interop subsystem is ambiguous".into());
        }
    }
    let object = result.ok_or("The normal game interop subsystem is unavailable")?;
    let plugin = runtime.field(object, "m_plugin")?;
    if runtime.class_name(runtime.object_class(plugin)) != "FM.GamePlugin.GamePlugin" {
        return Err("The ordinary game interop plugin is unavailable".into());
    }
    Ok(object)
}

impl PreparedTempoEvent {
    /// `target` must remain owned by the caller's retained binding root and its
    /// source/load/slot/possession proof must survive preparation. Only a real
    /// full Team tactic reference for the exact managed Team index is accepted.
    pub(super) fn prepare(
        runtime: &mut MainRuntime,
        target: P,
        team_index: u32,
        requested: TempoChoice,
    ) -> Result<Self, String> {
        runtime.require_main()?;
        let mut handles = Vec::with_capacity(8);
        let mut typed = Vec::with_capacity(3);
        let core = runtime.class("SI.Core.dll", "SI.Core.TypedValue")?;
        if !unsafe { (runtime.runtime.api.class_inited)(core) } {
            return Err("The ordinary TypedValue pools are not initialized".into());
        }
        let dispose = runtime.exact_method(core, "Dispose", &[], "System.Void", false)?;
        let dispose = exact_token(runtime, dispose, 0x06000696)?;
        let result = (|| {
            let base = runtime.class("FM.UI.dll", "FM.UI.TacticReference")?;
            if !runtime.derives_from(target, base)?
                || runtime.class_name(runtime.object_class(target)) != "FM.UI.TeamTacticReference"
            {
                return Err("The normal Tempo target is not a game tactic reference".into());
            }
            let index = runtime.field(target, "m_index")?;
            let full = runtime.field(target, "m_is_full_tactic")?;
            let table_type = runtime.field(target, "m_type")?;
            if runtime.runtime.number(index)? != u64::from(team_index)
                || runtime.runtime.number(table_type)? != 24
                || runtime.value(full).as_bool() != Some(true)
            {
                return Err("The full tactic target is not the verified managed Team".into());
            }
            let target = runtime.retain(target)?;
            handles.push(target);
            let interop = subsystem(runtime)?;
            let subsystem = runtime.retain(interop)?;
            handles.push(subsystem);
            let send = runtime.exact_method(
                runtime.object_class(interop),
                "SendEvent",
                &[
                    "System.UInt32",
                    "SI.Interop.InteropReference",
                    "SI.Core.TypedValue",
                ],
                "System.Void",
                false,
            )?;
            exact_token(runtime, send, 0x0600008e)?;
            let record_class = runtime.class("SI.Core.dll", "SI.Core.Record")?;
            let ctor = runtime.exact_method(
                record_class,
                ".ctor",
                &["System.Int32"],
                "System.Void",
                false,
            )?;
            let ctor = exact_token(runtime, ctor, 0x0600033f)?;
            let dictionary = unsafe { (runtime.runtime.api.class_parent)(record_class) };
            let add = runtime.exact_method(
                dictionary,
                "Add",
                &["System.UInt32", "SI.Core.TypedValue"],
                "System.Void",
                false,
            )?;
            let record = runtime.new_object(record_class)?;
            let record_handle = runtime.retain(record)?;
            handles.push(record_handle);
            let mut capacity = 2i32;
            runtime.invoke(ctor, record, &mut [(&mut capacity as *mut i32).cast()])?;
            let create_selector = runtime.exact_method(
                core,
                "Create",
                &["System.SByte"],
                "SI.Core.TypedValue",
                true,
            )?;
            let create_selector = exact_token(runtime, create_selector, 0x0600068a)?;
            let create_ordinal = runtime.exact_method(
                core,
                "Create",
                &["System.Int32"],
                "SI.Core.TypedValue",
                true,
            )?;
            let create_ordinal = exact_token(runtime, create_ordinal, 0x0600068c)?;
            let mut selector = requested.kind().selector();
            let mut ordinal = i32::from(requested.native_ordinal());
            let selector_value = runtime.invoke(
                create_selector,
                ptr::null_mut(),
                &mut [(&mut selector as *mut i8).cast()],
            )?;
            let selector_handle = runtime.retain(selector_value)?;
            handles.push(selector_handle);
            typed.push(selector_handle);
            let ordinal_value = runtime.invoke(
                create_ordinal,
                ptr::null_mut(),
                &mut [(&mut ordinal as *mut i32).cast()],
            )?;
            let ordinal_handle = runtime.retain(ordinal_value)?;
            handles.push(ordinal_handle);
            typed.push(ordinal_handle);
            if runtime.typed_value(selector_value)?.as_i64()
                != Some(i64::from(requested.kind().selector()))
                || runtime.typed_value(ordinal_value)?.as_i64() != Some(i64::from(ordinal))
            {
                return Err(
                    "The ordinary typed Tempo payload differs from its fixed values".into(),
                );
            }
            let mut instruction_key = INSTRUCTION_KEY;
            let mut ordinal_key = ORDINAL_KEY;
            runtime.invoke(
                add,
                record,
                &mut [(&mut instruction_key as *mut u32).cast(), selector_value],
            )?;
            runtime.invoke(
                add,
                record,
                &mut [(&mut ordinal_key as *mut u32).cast(), ordinal_value],
            )?;
            let get_reference = runtime.exact_method(
                core,
                "GetReferenceTypedValue",
                &[],
                "SI.Core.ReferenceTypedValue",
                true,
            )?;
            let get_reference = exact_token(runtime, get_reference, 0x060006a6)?;
            let data = runtime.invoke(get_reference, ptr::null_mut(), &mut [])?;
            if runtime.class_name(runtime.object_class(data)) != "SI.Core.ReferenceTypedValue" {
                return Err("The normal record wrapper has an unexpected type".into());
            }
            let data_handle = runtime.retain(data)?;
            handles.push(data_handle);
            typed.push(data_handle);
            let parent = unsafe { (runtime.runtime.api.class_parent)(runtime.object_class(data)) };
            let set = runtime.exact_method(
                parent,
                "set_Value",
                &["System.Object"],
                "System.Void",
                false,
            )?;
            let set = exact_token(runtime, set, 0x060006c6)?;
            runtime.invoke(set, data, &mut [record])?;
            if runtime.runtime.payload(data)? != record {
                return Err(
                    "The normal Tempo record wrapper did not retain its actual payload".into(),
                );
            }
            Ok(data_handle)
        })();
        match result {
            Ok(data) => Ok(Self {
                handles,
                typed,
                data,
                dispose,
                requested,
            }),
            Err(error) => {
                for handle in typed.iter().rev() {
                    if let Ok(object) = runtime.object(*handle) {
                        let _ = runtime.invoke(dispose, object, &mut []);
                    }
                }
                for handle in handles.into_iter().rev() {
                    let _ = runtime.release(handle);
                }
                Err(error)
            }
        }
    }

    /// Prepare the exact ordinary native parser input on main. The subsequent
    /// closed event runs on EngineScope, so the main/UI queue is not mistaken
    /// for a same-world native mutation boundary.
    pub(super) fn encode_for_engine(
        &self,
        runtime: &mut MainRuntime,
    ) -> Result<EncodedTempoRecord, String> {
        runtime.require_main()?;
        let mut handles = Vec::with_capacity(4);
        let mut writer = None;
        let mut close = None;
        let result = (|| {
            let serializer_class =
                runtime.class("FM.GamePlugin.dll", "FM.GamePlugin.GameRecordSerialisation")?;
            if !unsafe { (runtime.runtime.api.class_inited)(serializer_class) } {
                return Err("The ordinary game serializer is not initialized".into());
            }
            let instance = runtime.exact_method(
                serializer_class,
                "get_Instance",
                &[],
                "FM.GamePlugin.GameRecordSerialisation",
                true,
            )?;
            let instance = exact_token(runtime, instance, 0x060000cc)?;
            let serializer = runtime.invoke(instance, ptr::null_mut(), &mut [])?;
            if runtime.class_name(runtime.object_class(serializer))
                != "FM.GamePlugin.GameRecordSerialisation"
            {
                return Err("The initialized game serializer has an unexpected type".into());
            }
            handles.push(runtime.retain(serializer)?);
            let base = runtime.class("SI.Core.dll", "SI.Core.RecordSerialisation")?;
            let write = runtime.exact_method(
                base,
                "WriteTypedValue",
                &["System.IO.BinaryWriter", "SI.Core.TypedValue"],
                "System.Void",
                false,
            )?;
            let write = exact_token(runtime, write, 0x0600034d)?;
            let stream_class = runtime.class("mscorlib.dll", "System.IO.MemoryStream")?;
            let stream_ctor = runtime.exact_method(
                stream_class,
                ".ctor",
                &["System.Int32"],
                "System.Void",
                false,
            )?;
            let length =
                runtime.exact_method(stream_class, "get_Length", &[], "System.Int64", false)?;
            let array =
                runtime.exact_method(stream_class, "ToArray", &[], "System.Byte[]", false)?;
            let stream = runtime.new_object(stream_class)?;
            handles.push(runtime.retain(stream)?);
            let mut capacity = 256i32;
            runtime.invoke(
                stream_ctor,
                stream,
                &mut [(&mut capacity as *mut i32).cast()],
            )?;
            let writer_class = runtime.class("mscorlib.dll", "System.IO.BinaryWriter")?;
            let writer_ctor = runtime.exact_method(
                writer_class,
                ".ctor",
                &["System.IO.Stream"],
                "System.Void",
                false,
            )?;
            let close_method =
                runtime.exact_method(writer_class, "Close", &[], "System.Void", false)?;
            let output = runtime.new_object(writer_class)?;
            handles.push(runtime.retain(output)?);
            runtime.invoke(writer_ctor, output, &mut [stream])?;
            writer = Some(output);
            close = Some(close_method);
            let data = runtime.object(self.data)?;
            runtime.invoke(write, serializer, &mut [output, data])?;
            let size = runtime.invoke(length, stream, &mut [])?;
            let size = runtime.runtime.number(size)?;
            if size == 0 || size > 512 {
                return Err("The fixed two-field Tempo record exceeds its serialized bound".into());
            }
            let bytes = runtime.invoke(array, stream, &mut [])?;
            let class = runtime.object_class(bytes);
            if runtime.class_name(class) != "System.Byte[]"
                || unsafe { (runtime.runtime.api.array_element_size)(class) } != 1
            {
                return Err("The ordinary serializer did not return a byte array".into());
            }
            // Pin the exact byte array while copying it; no moving-GC premise
            // or guessed managed header/element layout is needed.
            if runtime.runtime.objects.len() >= 12_000 {
                return Err("Managed handle budget reached".into());
            }
            let pinned = unsafe { (runtime.runtime.api.handle_new)(bytes, true) };
            if pinned == 0 {
                return Err("Cannot pin the ordinary Tempo record byte array".into());
            }
            runtime.runtime.objects.insert(pinned);
            handles.push(pinned);
            let bytes = runtime.object(pinned)?;
            let count = unsafe { (runtime.runtime.api.array_length)(bytes) };
            let header = unsafe { (runtime.runtime.api.array_header)() };
            if count != size as usize || header > 256 {
                return Err("Ordinary Tempo byte-array layout changed".into());
            }
            let bytes =
                unsafe { std::slice::from_raw_parts(bytes.cast::<u8>().add(header), count) }
                    .to_vec();
            Ok(EncodedTempoRecord {
                bytes,
                requested: self.requested,
            })
        })();
        let closed = match (writer, close) {
            (Some(writer), Some(close)) => runtime.invoke(close, writer, &mut []).map(|_| ()),
            _ => Ok(()),
        };
        for handle in handles.into_iter().rev() {
            let _ = runtime.release(handle);
        }
        match (result, closed) {
            (Ok(value), Ok(())) => Ok(value),
            (Err(error), _) | (_, Err(error)) => Err(error),
        }
    }

    /// SendEvent serializes synchronously before queueing the native event.
    /// Cleanup releases only this preparation's objects, never a foreign root.
    pub(super) fn cleanup(&mut self, runtime: &mut MainRuntime) -> Result<(), String> {
        runtime.require_main()?;
        let mut error = None;
        while let Some(handle) = self.typed.pop() {
            match runtime
                .object(handle)
                .and_then(|object| runtime.invoke(self.dispose, object, &mut []).map(|_| ()))
            {
                Ok(()) => (),
                Err(reason) => {
                    error.get_or_insert(reason);
                }
            }
        }
        while let Some(handle) = self.handles.pop() {
            if let Err(reason) = runtime.release(handle) {
                error.get_or_insert(reason);
            }
        }
        if let Some(error) = error {
            Err(error)
        } else {
            Ok(())
        }
    }
}
