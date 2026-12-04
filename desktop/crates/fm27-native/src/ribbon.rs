//! An owned UIToolkit action in FM27's real primary navigation bar.
//!
//! Evidence: ribbon-model/asset-primary-visualtrees.json, asset-menubar.json,
//! asset-navigation-tab.json and verified-delegate-interop.json. This is not the
//! phone HomeRibbon. We never change the game's navigation records or delegates.
//! All UI access goes through exact-signature IL2CPP public API invocation on a
//! verified Unity/AppKit main thread. The existing System.Action AOT P/Invoke
//! wrapper is selected by Marshal.GetDelegateForFunctionPointer; no Delegate or
//! MethodInfo layouts are constructed or written.
use crate::runtime::MainRuntime;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::HashSet,
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

type P = *mut c_void;
const OWNED_NAME: &str = "FM27AssistantNavigationButton";
const ELEMENT: &str = "UnityEngine.UIElements.VisualElement";
const MAX_NODES: usize = 8192;
const MAX_DEPTH: usize = 64;
const MAX_CHILDREN: usize = 512;

unsafe extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(queue: P, context: P, function: extern "C" fn(P));
    fn dispatch_after_f(when: u64, queue: P, context: P, function: extern "C" fn(P));
    fn dispatch_time(when: u64, delta: i64) -> u64;
}

static STARTED: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static STATUS: Mutex<Option<Value>> = Mutex::new(None);

fn report(stage: &str, count: u64, error: Option<&str>) {
    if let Ok(mut status) = STATUS.lock() {
        let last_scan = status
            .as_ref()
            .and_then(|value| value.get("lastScan"))
            .cloned();
        *status = Some(
            json!({"stage":stage,"installs":count,"error":error.map(|s|s.chars().take(500).collect::<String>()),
            "ownedName":OWNED_NAME,"target":"MainNavigationBar/MenuBar/ManagingClubButtons","lastScan":last_scan}),
        );
    }
}

fn report_scan(documents: usize, visited: usize, matches: usize, micros: u64) {
    if let Ok(mut status) = STATUS.lock() {
        if let Some(value) = status.as_mut().and_then(Value::as_object_mut) {
            value.insert("lastScan".into(), json!({"documents":documents,"visited":visited,"matches":matches,"searchMicros":micros}));
        }
    }
}

/// Read-only diagnostics; contains no native pointers or credentials.
pub(crate) fn status() -> Value {
    let mut value = STATUS
        .lock()
        .ok()
        .and_then(|value| value.clone())
        .unwrap_or_else(|| json!({"stage":"notStarted"}));
    if crate::native_page::enabled() {
        value["page"] = crate::native_page::status();
    }
    value
}

/// Call only after the adapter has verified this exact game image and identity.
/// Does not open the assistant or invoke AI. Installs when the real club menu is
/// attached; a single one-second main-queue task follows menu reconstruction.
pub(crate) fn start(game_assembly: &Path) -> Result<(), String> {
    if !game_assembly.is_absolute() {
        return Err("Game image path must be absolute".into());
    }
    if STARTED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    report("waitingMainThread", 0, None);
    let config = Box::new(Config {
        path: game_assembly.to_path_buf(),
        generation,
    });
    unsafe {
        dispatch_async_f(main_queue(), Box::into_raw(config).cast(), tick);
    }
    Ok(())
}

/// Removes only this module's button/callback and frees its owned GC handles.
/// Older queued ticks are invalidated even if a subsequent start is scheduled.
pub(crate) fn stop() {
    if !STARTED.swap(false, Ordering::AcqRel) {
        return;
    }
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel);
    unsafe {
        dispatch_async_f(
            main_queue(),
            Box::into_raw(Box::new(generation)).cast(),
            dispose,
        );
    }
}

unsafe fn main_queue() -> P {
    ptr::addr_of!(_dispatch_main_q).cast_mut().cast()
}
struct Config {
    path: PathBuf,
    generation: u64,
}
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

struct Methods {
    find_documents: P,
    document_root: P,
    name: P,
    parent: P,
    panel: P,
    child_count: P,
    child_at: P,
    set_name: P,
    set_tooltip: P,
    add_class: P,
    add: P,
    remove: P,
    button_ctor: P,
    set_text: P,
    add_clicked: P,
    remove_clicked: P,
    make_delegate: P,
    button_class: P,
    group_class: P,
    document_type: P,
    action_type: P,
}

impl Methods {
    fn load(runtime: &mut MainRuntime) -> Result<Self, String> {
        let element = runtime.class("UnityEngine.UIElementsModule.dll", ELEMENT)?;
        let button = runtime.class(
            "UnityEngine.UIElementsModule.dll",
            "UnityEngine.UIElements.Button",
        )?;
        let document = runtime.class(
            "UnityEngine.UIElementsModule.dll",
            "UnityEngine.UIElements.UIDocument",
        )?;
        let resources = runtime.class("UnityEngine.CoreModule.dll", "UnityEngine.Resources")?;
        let marshal = runtime.class("mscorlib.dll", "System.Runtime.InteropServices.Marshal")?;
        let action = runtime.class("mscorlib.dll", "System.Action")?;
        let group = runtime.class("SI.Bindable.dll", "SI.Bindable.ButtonGroup")?;
        Ok(Self {
            find_documents: runtime.exact_method(
                resources,
                "FindObjectsOfTypeAll",
                &["System.Type"],
                "UnityEngine.Object[]",
                true,
            )?,
            document_root: runtime.exact_method(
                document,
                "get_rootVisualElement",
                &[],
                ELEMENT,
                false,
            )?,
            name: runtime.exact_method(element, "get_name", &[], "System.String", false)?,
            parent: runtime.exact_method(element, "get_parent", &[], ELEMENT, false)?,
            panel: runtime.exact_method(
                element,
                "get_panel",
                &[],
                "UnityEngine.UIElements.IPanel",
                false,
            )?,
            child_count: runtime.exact_method(
                element,
                "get_childCount",
                &[],
                "System.Int32",
                false,
            )?,
            child_at: runtime.exact_method(
                element,
                "ElementAt",
                &["System.Int32"],
                ELEMENT,
                false,
            )?,
            set_name: runtime.exact_method(
                element,
                "set_name",
                &["System.String"],
                "System.Void",
                false,
            )?,
            set_tooltip: runtime.exact_method(
                element,
                "set_tooltip",
                &["System.String"],
                "System.Void",
                false,
            )?,
            add_class: runtime.exact_method(
                element,
                "AddToClassList",
                &["System.String"],
                "System.Void",
                false,
            )?,
            add: runtime.exact_method(element, "Add", &[ELEMENT], "System.Void", false)?,
            remove: runtime.exact_method(
                element,
                "RemoveFromHierarchy",
                &[],
                "System.Void",
                false,
            )?,
            button_ctor: runtime.exact_method(button, ".ctor", &[], "System.Void", false)?,
            set_text: runtime.exact_method(
                button,
                "set_text",
                &["System.String"],
                "System.Void",
                false,
            )?,
            add_clicked: runtime.exact_method(
                button,
                "add_clicked",
                &["System.Action"],
                "System.Void",
                false,
            )?,
            remove_clicked: runtime.exact_method(
                button,
                "remove_clicked",
                &["System.Action"],
                "System.Void",
                false,
            )?,
            make_delegate: runtime.exact_method(
                marshal,
                "GetDelegateForFunctionPointer",
                &["System.IntPtr", "System.Type"],
                "System.Delegate",
                true,
            )?,
            button_class: button,
            group_class: group,
            document_type: runtime.type_object(document)?,
            action_type: runtime.type_object(action)?,
        })
    }
}

struct Owned {
    button: usize,
    target: usize,
}
struct State {
    runtime: MainRuntime,
    methods: Methods,
    action: usize,
    owned: Option<Owned>,
    generation: u64,
    installs: u64,
    type_handles: Vec<usize>,
    next_search: Instant,
}

impl State {
    fn new(config: &Config) -> Result<Self, String> {
        let mut runtime = MainRuntime::borrow(&config.path)?;
        let methods = Methods::load(&mut runtime)?;
        let document_handle = runtime.retain(methods.document_type)?;
        let action_type_handle = runtime.retain(methods.action_type)?;
        let mut native_pointer = clicked as *const () as usize;
        let mut args = [
            (&mut native_pointer as *mut usize).cast(),
            methods.action_type,
        ];
        let action = runtime.invoke(methods.make_delegate, ptr::null_mut(), &mut args)?;
        if runtime.class_name(runtime.object_class(action)) != "System.Action" {
            return Err("The existing Action marshal wrapper did not return System.Action".into());
        }
        let action = runtime.retain(action)?;
        Ok(Self {
            runtime,
            methods,
            action,
            owned: None,
            generation: config.generation,
            installs: 0,
            type_handles: vec![document_handle, action_type_handle],
            next_search: Instant::now(),
        })
    }

    fn name(&mut self, element: P) -> Result<String, String> {
        let value = self.runtime.invoke(self.methods.name, element, &mut [])?;
        if value.is_null() {
            return Ok(String::new());
        }
        self.runtime
            .value(value)
            .as_str()
            .map(str::to_owned)
            .ok_or("Visual element name is not a string".into())
    }

    fn children(&mut self, element: P) -> Result<Vec<P>, String> {
        let value = self
            .runtime
            .invoke(self.methods.child_count, element, &mut [])?;
        let count = self
            .runtime
            .value(value)
            .as_i64()
            .ok_or("Visual child count is not an integer")?;
        if count < 0 || count as usize > MAX_CHILDREN {
            return Err("Visual child count exceeds bounds".into());
        }
        let mut result = Vec::with_capacity(count as usize);
        for index in 0..count as i32 {
            let mut index = index;
            let child = self.runtime.invoke(
                self.methods.child_at,
                element,
                &mut [(&mut index as *mut i32).cast()],
            )?;
            if !child.is_null() {
                result.push(child);
            }
        }
        Ok(result)
    }

    fn is_attached(&mut self, element: P) -> Result<bool, String> {
        Ok(!self
            .runtime
            .invoke(self.methods.panel, element, &mut [])?
            .is_null())
    }

    fn owned_is_current(&mut self) -> Result<bool, String> {
        let Some(owned) = self.owned.as_ref() else {
            return Ok(false);
        };
        let button = self.runtime.object(owned.button)?;
        let target = self.runtime.object(owned.target)?;
        if !self.is_attached(target)? || self.name(target)? != "ManagingClubButtons" {
            return Ok(false);
        }
        let parent = self.runtime.invoke(self.methods.parent, button, &mut [])?;
        Ok(parent == target && self.name(button)? == OWNED_NAME)
    }

    fn remove_owned(&mut self) -> Result<(), String> {
        let Some(owned) = self.owned.as_ref() else {
            return Ok(());
        };
        let button_handle = owned.button;
        let target_handle = owned.target;
        let button = self.runtime.object(button_handle)?;
        let action = self.runtime.object(self.action)?;
        // Detach first: a failed hierarchy operation must not leave a visible
        // entry whose click handler has already been removed. Object identity
        // is our GC handle, never a name-based wildcard.
        self.runtime.invoke(self.methods.remove, button, &mut [])?;
        let callback_result =
            self.runtime
                .invoke(self.methods.remove_clicked, button, &mut [action]);
        self.owned = None;
        let _ = self.runtime.release(button_handle);
        let _ = self.runtime.release(target_handle);
        callback_result.map(|_| ())
    }

    fn find_target(&mut self) -> Result<Option<P>, String> {
        let started = Instant::now();
        let mut document_count = 0;
        let mut visited_count = 0;
        let mut match_count = 0;
        let document_type = self.runtime.object(self.type_handles[0])?;
        let documents = self.runtime.invoke(
            self.methods.find_documents,
            ptr::null_mut(),
            &mut [document_type],
        )?;
        let array_handle = self.runtime.retain(documents)?;
        let result = (|| {
            let documents = self.runtime.object_array(documents, 128)?;
            document_count = documents.len();
            let mut stack = Vec::new();
            for document in documents {
                let root = self
                    .runtime
                    .invoke(self.methods.document_root, document, &mut [])?;
                if !root.is_null() && self.is_attached(root)? {
                    stack.push((root, 0usize, 0u8));
                }
            }
            let mut visited = HashSet::new();
            let mut candidate = None;
            while let Some((element, depth, path)) = stack.pop() {
                if !visited.insert(element as usize) {
                    continue;
                }
                visited_count = visited.len();
                if visited.len() > MAX_NODES || depth > MAX_DEPTH {
                    return Err("Primary navigation search exceeds bounds".into());
                }
                let name = self.name(element)?;
                let path = next_path(path, &name);
                let children = self.children(element)?;
                if name == "ManagingClubButtons"
                    && path == 7
                    && self.runtime.object_class(element) == self.methods.group_class
                {
                    let mut names = Vec::new();
                    for child in &children {
                        names.push(self.name(*child)?);
                    }
                    if valid_anchors(&names) && self.is_attached(element)? {
                        match_count += 1;
                        if candidate.replace(element).is_some() {
                            return Err("Primary navigation target is ambiguous".into());
                        }
                    }
                }
                if !(name == "MenuBody" && path == 0) {
                    for child in children.into_iter().rev() {
                        stack.push((child, depth + 1, path));
                    }
                }
            }
            Ok(candidate)
        })();
        let _ = self.runtime.release(array_handle);
        report_scan(
            document_count,
            visited_count,
            match_count,
            started.elapsed().as_micros().min(u64::MAX as u128) as u64,
        );
        result
    }

    fn insert(&mut self, target: P) -> Result<(), String> {
        // Never take over an element installed by another owner or older DLL.
        for child in self.children(target)? {
            if self.name(child)? == OWNED_NAME {
                return Err("An assistant navigation element already exists".into());
            }
        }
        let target_handle = self.runtime.retain(target)?;
        let button = match self.runtime.new_object(self.methods.button_class) {
            Ok(button) => button,
            Err(error) => {
                let _ = self.runtime.release(target_handle);
                return Err(error);
            }
        };
        let button_handle = match self.runtime.retain(button) {
            Ok(handle) => handle,
            Err(error) => {
                let _ = self.runtime.release(target_handle);
                return Err(error);
            }
        };
        let result = (|| {
            self.runtime
                .invoke(self.methods.button_ctor, button, &mut [])?;
            for (method, value) in [
                (self.methods.set_name, OWNED_NAME),
                (self.methods.set_text, "Asistan"),
                (self.methods.set_tooltip, "FM Assistant’ı aç"),
            ] {
                let value = self.runtime.new_string(value)?;
                self.runtime.invoke(method, button, &mut [value])?;
            }
            // Classes are from the shipped navigation-tab-portal-default asset
            // and primary navigation layout. No inline style struct ABI guesses.
            for class in [
                "navigation-tab-portal-default-active-false",
                "margin-horizontal-global-gap-none",
                "portal-text",
                "thematic-md",
                "padding-horizontal-global-padding-regular",
                "align-self-stretch-class",
            ] {
                let class = self.runtime.new_string(class)?;
                self.runtime
                    .invoke(self.methods.add_class, button, &mut [class])?;
            }
            let action = self.runtime.object(self.action)?;
            self.runtime
                .invoke(self.methods.add_clicked, button, &mut [action])?;
            self.runtime
                .invoke(self.methods.add, target, &mut [button])?;
            Ok(())
        })();
        if result.is_err() {
            let _ = self.runtime.invoke(self.methods.remove, button, &mut []);
            let _ = self.runtime.release(button_handle);
            let _ = self.runtime.release(target_handle);
            return result;
        }
        self.owned = Some(Owned {
            button: button_handle,
            target: target_handle,
        });
        self.installs = self.installs.saturating_add(1);
        Ok(())
    }

    fn update(&mut self) -> Result<(), String> {
        if self.owned_is_current()? {
            report("installed", self.installs, None);
            return Ok(());
        }
        self.remove_owned()?;
        if Instant::now() < self.next_search {
            return Ok(());
        }
        // Missing/rebuilding menus do not cause a full reflection walk every
        // second while the player is at the start screen.
        self.next_search = Instant::now() + Duration::from_secs(5);
        match self.find_target()? {
            Some(target) => {
                self.insert(target)?;
                self.next_search = Instant::now();
                report("installed", self.installs, None);
            }
            None => report("waitingClubNavigation", self.installs, None),
        }
        Ok(())
    }

    fn dispose(&mut self) {
        let _ = self.remove_owned();
        let _ = self.runtime.release(self.action);
        for handle in self.type_handles.drain(..) {
            let _ = self.runtime.release(handle);
        }
    }
}

// Path checks are intentionally specific to the shipped desktop menu assets.
fn next_path(path: u8, name: &str) -> u8 {
    match name {
        "MainNavigationBar" => 1,
        "GlobalNavigationTutorialAnchor" if path & 1 != 0 => path | 2,
        "MenuBar" if path & 3 == 3 => path | 4,
        _ => path,
    }
}
fn valid_anchors(children: &[String]) -> bool {
    children
        .iter()
        .filter(|name| name.as_str() == "SquadButton")
        .count()
        == 1
        && children
            .iter()
            .filter(|name| name.as_str() == "ClubTacticsButton")
            .count()
            == 1
}

extern "C" fn clicked() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if crate::native_page::enabled() {
            crate::native_page::open_from_navigation();
        } else {
            crate::overlay::open_from_navigation();
        }
    }));
}

extern "C" fn tick(context: P) {
    let config = unsafe { Box::from_raw(context.cast::<Config>()) };
    if !STARTED.load(Ordering::Acquire) || GENERATION.load(Ordering::Acquire) != config.generation {
        return;
    }
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        STATE.with(|cell| {
            let mut state = cell
                .try_borrow_mut()
                .map_err(|_| "Navigation update is already active".to_string())?;
            if state
                .as_ref()
                .is_some_and(|s| s.generation != config.generation)
            {
                if let Some(previous) = state.as_mut() {
                    previous.dispose();
                }
                *state = None;
            }
            if state.is_none() {
                *state = Some(State::new(&config)?);
            }
            let state = state.as_mut().ok_or("Navigation state is unavailable")?;
            state.update().inspect_err(|error| {
                report("retrying", state.installs, Some(error));
            })
        })
    }));
    match outcome {
        Ok(Err(error)) => report(
            "retrying",
            status()
                .get("installs")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            Some(&error),
        ),
        Err(_) => report("retrying", 0, Some("Navigation update was interrupted")),
        _ => {}
    }
    if STARTED.load(Ordering::Acquire) && GENERATION.load(Ordering::Acquire) == config.generation {
        unsafe {
            dispatch_after_f(
                dispatch_time(0, 1_000_000_000),
                main_queue(),
                Box::into_raw(config).cast(),
                tick,
            );
        }
    }
}

extern "C" fn dispose(context: P) {
    let generation = unsafe { *Box::from_raw(context.cast::<u64>()) };
    let _ = catch_unwind(AssertUnwindSafe(|| {
        STATE.with(|cell| {
            if let Ok(mut value) = cell.try_borrow_mut() {
                if value.as_ref().is_some_and(|s| s.generation == generation) {
                    if let Some(state) = value.as_mut() {
                        state.dispose();
                    }
                    *value = None;
                    report("stopped", 0, None);
                }
            }
        })
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn target_requires_verified_main_menu_ancestry_and_both_club_anchors() {
        let mut path = 0;
        for name in [
            "MainNavigationBar",
            "GlobalNavigationTutorialAnchor",
            "MenuBar",
            "ManagingClubButtons",
        ] {
            path = next_path(path, name);
        }
        assert_eq!(path, 7);
        let mut phone = 0;
        for name in ["HomeRibbon", "MenuBar", "ManagingClubButtons"] {
            phone = next_path(phone, name);
        }
        assert_ne!(phone, 7);
        assert!(valid_anchors(&[
            "SquadButton".into(),
            "ClubTacticsButton".into()
        ]));
        assert!(!valid_anchors(&["SquadButton".into()]));
        assert!(!valid_anchors(&[
            "SquadButton".into(),
            "SquadButton".into(),
            "ClubTacticsButton".into()
        ]));
    }
}
