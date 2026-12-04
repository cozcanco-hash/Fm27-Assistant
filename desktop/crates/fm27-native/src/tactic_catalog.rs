//! Exact shipped tactical constants plus bounded reads of the game's already
//! loaded instruction asset. Schema membership is never write permission.
use super::*;
use std::sync::OnceLock;

static SCHEMA: OnceLock<Result<Value, String>> = OnceLock::new();
static NATIVE_ORDER: OnceLock<Result<Value, String>> = OnceLock::new();
fn native_order() -> Result<&'static Value, String> {
    NATIVE_ORDER
        .get_or_init(|| {
            serde_json::from_str(include_str!("native_tactic_options.json"))
                .map_err(|_| "Pinned native tactical option order is invalid".into())
        })
        .as_ref()
        .map_err(Clone::clone)
}
fn native_ordinal(instruction: i64, option: i64) -> Result<Option<u64>, String> {
    Ok(native_order()?["selectors"]
        .as_array()
        .ok_or("Native selector order is missing")?
        .iter()
        .find(|row| row["instructionId"].as_i64() == Some(instruction))
        .and_then(|row| row["options"].as_array())
        .and_then(|rows| {
            rows.iter()
                .find(|row| row["optionId"].as_i64() == Some(option))
        })
        .and_then(|row| row["nativeOrdinal"].as_u64()))
}

fn schema() -> Result<&'static Value, String> {
    SCHEMA
        .get_or_init(|| {
            serde_json::from_str(include_str!("tactic_schema.json"))
                .map_err(|_| "Pinned tactic schema is invalid".into())
        })
        .as_ref()
        .map_err(Clone::clone)
}
pub(super) fn entry(group: &str, value: i64) -> Result<Value, String> {
    schema()?["groups"]
        .as_array()
        .ok_or("Missing tactic schema groups")?
        .iter()
        .find(|row| row["group"] == group)
        .and_then(|row| row["entries"].as_array())
        .and_then(|entries| {
            entries
                .iter()
                .find(|row| row["nativeValue"].as_i64() == Some(value))
        })
        .map(|row| json!({"key":row["key"],"nativeValue":value}))
        .ok_or("Observed tactical value is not in this game's pinned enum".into())
}
pub(super) fn literal_catalog() -> Result<Value, String> {
    let schema = schema()?;
    let groups: Vec<_> = schema["groups"].as_array().ok_or("Missing tactic schema groups")?.iter()
        .map(|group| json!({"group":group["group"],"gameType":group["gameType"],
            "underlyingType":group["underlyingType"],"entries":group["entries"].as_array().map(|rows| rows.iter()
                .map(|row|json!({"key":row["key"],"nativeValue":row["nativeValue"]})).collect::<Vec<_>>())})).collect();
    Ok(
        json!({"schemaVersion":1,"gameBuild":schema["gameBuild"],"metadataSha256":schema["metadataSha256"],
        "groups":groups,"runtimeValidated":false,"writeEnabled":false}),
    )
}
fn fixed(request: &Value, method: &str) -> Result<(), String> {
    if request["method"] != method
        || request.as_object().is_none_or(|object| {
            object
                .keys()
                .any(|key| !["method", "id", "token"].contains(&key.as_str()))
        })
    {
        return Err("Tactical catalog and readiness accept only fixed no-argument requests".into());
    }
    Ok(())
}
fn getter(
    runtime: &mut MainRuntime,
    class_name: &str,
    method: &str,
    result: &str,
    token: u32,
) -> Result<P, String> {
    let class = runtime.class("FM.UI.dll", class_name)?;
    let method = runtime.exact_method(class, method, &[], result, false)?;
    if unsafe { (runtime.runtime.api.method_token)(method) } != token {
        return Err("Tactical asset getter does not match pinned metadata".into());
    }
    Ok(method)
}
fn enum_number(runtime: &mut MainRuntime, object: P, expected: &str) -> Result<i64, String> {
    if object.is_null() || runtime.class_name(runtime.object_class(object)) != expected {
        return Err("Tactical asset enum has an unexpected type".into());
    }
    let value = runtime.field(object, "value__")?;
    runtime
        .value(value)
        .as_i64()
        .ok_or("Tactical enum value is not integral".into())
}
pub(super) fn observed_enum(
    runtime: &mut MainRuntime,
    object: P,
    group: &str,
    expected: &str,
) -> Result<Value, String> {
    entry(group, enum_number(runtime, object, expected)?)
}

struct Localization {
    valid: P,
    translated: P,
    language: String,
}
impl Localization {
    fn resolve(runtime: &mut MainRuntime) -> Result<Option<Self>, String> {
        let manager = runtime.class("SI.Core.dll", "SI.Translation.TranslationManager")?;
        if !unsafe { (runtime.runtime.api.class_inited)(manager) } {
            return Ok(None);
        }
        let available =
            runtime.exact_method(manager, "get_IsAvailable", &[], "System.Boolean", true)?;
        let language =
            runtime.exact_method(manager, "get_CurrentLanguage", &[], "System.String", true)?;
        if unsafe { (runtime.runtime.api.method_token)(available) } != 0x06000081
            || unsafe { (runtime.runtime.api.method_token)(language) } != 0x06000082
        {
            return Err("Translation manager does not match pinned metadata".into());
        }
        let ready = runtime.invoke(available, ptr::null_mut(), &mut [])?;
        if runtime.value(ready) != json!(true) {
            return Ok(None);
        }
        let value = runtime.invoke(language, ptr::null_mut(), &mut [])?;
        let language = runtime
            .value(value)
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
            .ok_or("Current translation language is invalid")?
            .to_owned();
        let class = runtime.class("SI.Core.dll", "SI.Translation.TranslationID")?;
        let valid = runtime.exact_method(class, "get_IsValid", &[], "System.Boolean", false)?;
        let translated =
            runtime.exact_method(class, "get_TranslatedString", &[], "System.String", false)?;
        if unsafe { (runtime.runtime.api.method_token)(valid) } != 0x06000073
            || unsafe { (runtime.runtime.api.method_token)(translated) } != 0x06000074
        {
            return Err("Translation ID does not match pinned metadata".into());
        }
        Ok(Some(Self {
            valid,
            translated,
            language,
        }))
    }
    fn text(&self, runtime: &mut MainRuntime, translation: P) -> Result<Option<String>, String> {
        if translation.is_null()
            || runtime.class_name(runtime.object_class(translation))
                != "SI.Translation.TranslationID"
        {
            return Ok(None);
        }
        let owner = runtime.retain(translation)?;
        let result = (|| {
            let this = runtime.value_argument(translation)?;
            let valid = runtime.invoke(self.valid, this, &mut [])?;
            if runtime.value(valid) != json!(true) {
                return Ok(None);
            }
            let text = runtime.invoke(self.translated, this, &mut [])?;
            let text = runtime.value(text);
            Ok(text
                .as_str()
                .and_then(|text| super::super::capture::display_text(text).ok())
                .filter(|text| !text.trim().is_empty() && text.len() <= 512))
        })();
        let _ = runtime.release(owner);
        result
    }
}
pub(super) fn instruction_scalar(path: &str, value: Value) -> Result<Value, String> {
    let property = path.strip_prefix("Tactic.").unwrap_or(path);
    let Some(row) = native_order()?["selectors"]
        .as_array()
        .ok_or("Native selector order is missing")?
        .iter()
        .find(|row| row["property"] == property)
    else {
        return Ok(value);
    };
    let Some(option) = value.as_i64() else {
        return Ok(value);
    };
    let instruction = row["instructionId"]
        .as_i64()
        .ok_or("Invalid native selector")?;
    let Some(ordinal) = native_ordinal(instruction, option)? else {
        return Ok(value);
    };
    let mut selected = entry("teamInstructionOption", option)?;
    selected["optionId"] = json!(option);
    selected["instructionId"] = json!(instruction);
    selected["nativeOrdinal"] = json!(ordinal);
    selected["source"] = json!("observedOptionHashScalar");
    Ok(selected)
}
pub(super) fn instruction_option(
    runtime: &mut MainRuntime,
    path: &str,
    payload: P,
) -> Result<Option<Value>, String> {
    let property = path.strip_prefix("Tactic.").unwrap_or(path);
    let Some(row) = native_order()?["selectors"]
        .as_array()
        .ok_or("Native selector order is missing")?
        .iter()
        .find(|row| row["property"] == property)
    else {
        return Ok(None);
    };
    let instruction = row["instructionId"]
        .as_i64()
        .ok_or("Invalid native selector")?;
    if runtime.class_name(runtime.object_class(payload)) != "FM.UI.TacticTeamInstructionOptionEntry"
    {
        return Ok(None);
    }
    let get = getter(
        runtime,
        "FM.UI.TacticTeamInstructionOptionEntry",
        "get_OptionID",
        "FM.UI.TacticTeamInstructionOptions",
        0x06000819,
    )?;
    let option = runtime.invoke(get, payload, &mut [])?;
    let option = enum_number(runtime, option, "FM.UI.TacticTeamInstructionOptions")?;
    let Some(ordinal) = native_ordinal(instruction, option)? else {
        return Err("The observed option does not belong to this native instruction".into());
    };
    let mut value = entry("teamInstructionOption", option)?;
    value["optionId"] = json!(option);
    value["instructionId"] = json!(instruction);
    value["nativeOrdinal"] = json!(ordinal);
    value["source"] = json!("observedOptionEntry");
    let localized = Localization::resolve(runtime)?;
    let get = getter(
        runtime,
        "FM.UI.TacticTeamInstructionOptionEntry",
        "get_NameTranslationID",
        "SI.Translation.TranslationID",
        0x0600081a,
    )?;
    let text = runtime.invoke(get, payload, &mut [])?;
    value["label"] = json!(localized
        .as_ref()
        .map(|localized| localized.text(runtime, text))
        .transpose()?
        .flatten());
    Ok(Some(value))
}
pub(super) fn read_loaded() -> Result<Value, String> {
    let executable = std::env::current_exe().map_err(|_| "Game executable is unavailable")?;
    let path = executable
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or("Invalid game bundle")?
        .join("Frameworks/GameAssembly.dylib");
    let mut runtime = MainRuntime::borrow(&path)?;
    let localization = Localization::resolve(&mut runtime)?;
    let system = runtime.runtime.binding_system()?;
    let before = current_anchor(&mut runtime.runtime, system)?;
    let guard = load_guard::pin(&mut runtime, &before.load_stamp)?;
    let resources = runtime.class("UnityEngine.CoreModule.dll", "UnityEngine.Resources")?;
    let find = runtime.exact_method(
        resources,
        "FindObjectsOfTypeAll",
        &["System.Type"],
        "UnityEngine.Object[]",
        true,
    )?;
    let static_class = runtime.class("FM.UI.dll", "FM.UI.StaticData")?;
    let kind = runtime.type_object(static_class)?;
    let objects = runtime.invoke(find, ptr::null_mut(), &mut [kind])?;
    runtime.retain(objects)?;
    let get_data = getter(
        &mut runtime,
        "FM.UI.StaticData",
        "get_TacticTeamInstructionData",
        "FM.UI.TacticTeamInstructionData",
        0x06000770,
    )?;
    let mut selected = None;
    for object in runtime.object_array(objects, 8)? {
        if object.is_null()
            || runtime.class_name(runtime.object_class(object)) != "FM.UI.StaticData"
        {
            return Err("Unexpected static-data owner".into());
        }
        let data = runtime.invoke(get_data, object, &mut [])?;
        if data.is_null() {
            continue;
        }
        if runtime.class_name(runtime.object_class(data)) != "FM.UI.TacticTeamInstructionData" {
            return Err("Unexpected tactical instruction asset".into());
        }
        let setup = runtime.field(data, "m_isSetup")?;
        if runtime.value(setup) != json!(true) {
            continue;
        }
        if selected.is_some_and(|previous| previous != data) {
            return Err("More than one initialized tactical instruction catalog is loaded".into());
        }
        selected = Some(data);
    }
    let data = selected.ok_or("The game's tactical instruction catalog is not initialized")?;
    runtime.retain(data)?;
    let array = runtime.field(data, "m_storedDataEntryList")?;
    runtime.retain(array)?;
    let entries = runtime.object_array(array, 256)?;
    if entries.is_empty() {
        return Err("The loaded tactical instruction catalog is empty".into());
    }
    let instruction = getter(
        &mut runtime,
        "FM.UI.TacticTeamInstructionEntry",
        "get_InstructionID",
        "FM.UI.TacticTeamInstructions",
        0x06000802,
    )?;
    let phase = getter(
        &mut runtime,
        "FM.UI.TacticTeamInstructionEntry",
        "get_PhaseID",
        "FM.UI.TeamInstructionPhaseID",
        0x06000803,
    )?;
    let options = getter(
        &mut runtime,
        "FM.UI.TacticTeamInstructionEntry",
        "get_InstructionOptionEntries",
        "FM.UI.TacticTeamInstructionOptionEntry[]",
        0x06000805,
    )?;
    let option = getter(
        &mut runtime,
        "FM.UI.TacticTeamInstructionOptionEntry",
        "get_OptionID",
        "FM.UI.TacticTeamInstructionOptions",
        0x06000819,
    )?;
    let instruction_name = getter(
        &mut runtime,
        "FM.UI.TacticTeamInstructionEntry",
        "get_NameTranslationID",
        "SI.Translation.TranslationID",
        0x06000804,
    )?;
    let option_name = getter(
        &mut runtime,
        "FM.UI.TacticTeamInstructionOptionEntry",
        "get_NameTranslationID",
        "SI.Translation.TranslationID",
        0x0600081a,
    )?;
    let option_description = getter(
        &mut runtime,
        "FM.UI.TacticTeamInstructionOptionEntry",
        "get_MainDescriptionTranslationID",
        "SI.Translation.TranslationID",
        0x0600081c,
    )?;
    let mut catalog = BTreeMap::new();
    let mut option_count = 0usize;
    for object in entries {
        if object.is_null()
            || runtime.class_name(runtime.object_class(object))
                != "FM.UI.TacticTeamInstructionEntry"
        {
            return Err("Unexpected tactical instruction entry".into());
        }
        let id = runtime.invoke(instruction, object, &mut [])?;
        let id = enum_number(&mut runtime, id, "FM.UI.TacticTeamInstructions")?;
        let phase_id = runtime.invoke(phase, object, &mut [])?;
        let phase_id = enum_number(&mut runtime, phase_id, "FM.UI.TeamInstructionPhaseID")?;
        let mut actual = entry("teamInstruction", id)?;
        let translated = runtime.invoke(instruction_name, object, &mut [])?;
        actual["label"] = json!(localization
            .as_ref()
            .map(|localization| localization.text(&mut runtime, translated))
            .transpose()?
            .flatten());
        let actual_phase = entry("instructionPhase", phase_id)?;
        let array = runtime.invoke(options, object, &mut [])?;
        runtime.retain(array)?;
        let mut actual_options = Vec::new();
        let mut seen_options = BTreeSet::new();
        for object in runtime.object_array(array, 128)? {
            option_count += 1;
            if option_count > 4096 {
                return Err("Tactical option catalog exceeds bounds".into());
            }
            if object.is_null()
                || runtime.class_name(runtime.object_class(object))
                    != "FM.UI.TacticTeamInstructionOptionEntry"
            {
                return Err("Unexpected tactical option entry".into());
            }
            let value = runtime.invoke(option, object, &mut [])?;
            let value = enum_number(&mut runtime, value, "FM.UI.TacticTeamInstructionOptions")?;
            if !seen_options.insert(value) {
                return Err("Duplicate tactical instruction option".into());
            }
            let mut observed = entry("teamInstructionOption", value)?;
            observed["ordinal"] = json!(actual_options.len());
            observed["catalogOrdinal"] = json!(actual_options.len());
            observed["nativeOrdinal"] = json!(native_ordinal(id, value)?);
            let name = runtime.invoke(option_name, object, &mut [])?;
            observed["label"] = json!(localization
                .as_ref()
                .map(|localization| localization.text(&mut runtime, name))
                .transpose()?
                .flatten());
            let description = runtime.invoke(option_description, object, &mut [])?;
            observed["description"] = json!(localization
                .as_ref()
                .map(|localization| localization.text(&mut runtime, description))
                .transpose()?
                .flatten());
            actual_options.push(observed);
        }
        if catalog
            .insert(
                (id, phase_id),
                json!({"instruction":actual,"phase":actual_phase,
            "options":actual_options,"currentSelectable":null}),
            )
            .is_some()
        {
            return Err("Duplicate tactical instruction/phase association".into());
        }
    }
    let after_language = Localization::resolve(&mut runtime)?.map(|value| value.language);
    if localization.as_ref().map(|value| &value.language) != after_language.as_ref() {
        return Err("Game language changed during tactical catalog read".into());
    }
    guard.check(&mut runtime, &before.load_stamp)?;
    if current_anchor(&mut runtime.runtime, system)? != before {
        return Err("Current team or loaded career changed during catalog read".into());
    }
    Ok(
        json!({"schemaVersion":1,"contextFingerprint":before.fingerprint()?,"catalogSource":"FM.UI.StaticData.TacticTeamInstructionData",
        "language":after_language,"nativeOrderSource":{"nativeImageSha256":native_order()?["nativeImageSha256"],"staticMappingVerified":true,"runtimeValidated":false},"associations":catalog.into_values().collect::<Vec<_>>(),"sourceObserved":true,"currentSelectabilityVerified":false,"writeEnabled":false}),
    )
}

pub(super) fn dispatch(request: &Value) -> Result<Value, String> {
    fixed(request, "tacticCatalog")?;
    if queue::on_main() {
        return Err("The tactical catalog coordinator must run off main".into());
    }
    let schema = literal_catalog()?;
    // Schema constants and loaded game associations remain separate; absence
    // of a loaded asset cannot silently make schema values selectable.
    match queue::call(super::Command::TacticCatalog) {
        Ok(observed) => {
            Ok(json!({"schema":schema,"observed":observed,"state":"observed","writeEnabled":false}))
        }
        Err(error) => Ok(
            json!({"schema":schema,"observed":null,"state":"schemaOnly","reason":error,"writeEnabled":false}),
        ),
    }
}
pub(super) fn readiness(request: &Value) -> Result<Value, String> {
    fixed(request, "tacticWriteReadiness")?;
    Ok(
        json!({"schemaVersion":1,"writeEnabled":false,"normalGameActions":true,
        "state":"runtimeVerificationRequired","verifiedInverse":false,
        "normalInstructionEvent":{"name":"EventFmxSetTacticTeamInstruction",
            "payload":{"unid":"instructionSelector","ptvl":"nativeAllowedOptionOrdinal"},
            "restore":"sameFixedEventWithPreviousOrdinal","allowedOrderSourceVerified":true,"allowedOrderVerified":false,
            "incrementDecrementAreUndo":false},
        "requirements":["activeTacticAndSlot","bothPossessionShapes","instructionOptionSelectability",
            "normalEventPayloadIdentity","readbackAndExactInverse"],
        "operations":[{"kind":"setTeamInstruction","enabled":false},
            {"kind":"setMentality","enabled":false},{"kind":"setFormation","enabled":false},
            {"kind":"setPlayerRole","enabled":false}]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_game_constants_are_separate_from_observed_selectability() {
        assert_eq!(entry("mentality", 4).unwrap()["key"], "Balanced");
        assert_eq!(
            entry("teamInstructionOption", 0x76596b65).unwrap()["key"],
            "PassingStyleMuchShorter"
        );
        assert!(entry("mentality", 12345).is_err());
        let schema = literal_catalog().unwrap();
        assert_eq!(schema["groups"].as_array().unwrap().len(), 6);
        assert_eq!(
            schema["groups"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| g["entries"].as_array().unwrap().len())
                .sum::<usize>(),
            275
        );
        assert_eq!(schema["runtimeValidated"], false);
        assert_eq!(schema["writeEnabled"], false);
    }
    #[test]
    fn native_ordinals_follow_native_bits_and_contextual_defaults_not_enum_hash_sorting() {
        let row = entry("teamInstructionOption", 0x76596b65).unwrap();
        assert_eq!(row["key"], "PassingStyleMuchShorter");
        assert_eq!(native_ordinal(1, 0x76596b65).unwrap(), Some(0));
        assert_eq!(native_ordinal(1, 0x58733056).unwrap(), Some(2));
        assert_eq!(native_ordinal(1, 0).unwrap(), None);
        assert_eq!(native_ordinal(2, 0x76596b65).unwrap(), None);
    }
    #[test]
    fn fixed_catalog_and_readiness_never_admit_a_caller_target_or_event() {
        for method in ["tacticCatalog", "tacticWriteReadiness"] {
            assert!(fixed(&json!({"method":method,"id":1,"token":"fixture"}), method).is_ok());
            for key in [
                "path",
                "target",
                "eventId",
                "instruction",
                "contexts",
                "address",
            ] {
                let mut request = json!({"method":method});
                request[key] = json!(1);
                assert!(fixed(&request, method).is_err());
            }
        }
        let status = readiness(&json!({"method":"tacticWriteReadiness"})).unwrap();
        assert_eq!(status["writeEnabled"], false);
        assert_eq!(status["verifiedInverse"], false);
    }
}
