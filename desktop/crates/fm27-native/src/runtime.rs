use serde_json::{json, Value};
use std::{
    collections::HashSet,
    ffi::{c_char, c_void, CStr, CString},
    path::Path,
    ptr,
};
#[path = "capture.rs"]
mod capture;
#[path = "load_guard.rs"]
pub(super) mod load_guard;
pub(crate) use load_guard::{NativeLoadAdmission, NativeLoadLease, NativeLoadWatch};
#[path = "prefetch.rs"]
mod prefetch;

/// Cleanup-only wakeup after the engine permit publishes idle. The delegate
/// may post an immutable-ID main-queue cleanup; it must not read game state,
/// invoke managed APIs, release GC handles, block or dispatch gameplay here.
pub(crate) fn native_engine_became_idle() {
    prefetch::native_engine_became_idle();
}

type P = *mut c_void;
unsafe extern "C" {
    fn dlopen(path: *const c_char, flags: i32) -> P;
    fn dlsym(handle: P, name: *const c_char) -> P;
    fn dlclose(handle: P) -> i32;
}

#[cfg(test)]
mod attachment_tests {
    use super::*;
    use std::cell::Cell;
    thread_local! {
        static EXISTING: Cell<bool> = const { Cell::new(false) };
        static ATTACHES: Cell<usize> = const { Cell::new(0) };
        static DETACHES: Cell<usize> = const { Cell::new(0) };
    }
    unsafe extern "C" fn current() -> P {
        if EXISTING.get() {
            ptr::dangling_mut::<c_void>()
        } else {
            ptr::null_mut()
        }
    }
    unsafe extern "C" fn domain() -> P {
        ptr::dangling_mut::<c_void>()
    }
    unsafe extern "C" fn attach(_: P) -> P {
        ATTACHES.set(ATTACHES.get() + 1);
        ptr::dangling_mut::<c_void>()
    }
    unsafe extern "C" fn detach(_: P) {
        DETACHES.set(DETACHES.get() + 1);
    }
    fn enter() -> ThreadAttachment {
        ThreadAttachment::enter(current, domain, attach, detach).unwrap()
    }

    #[test]
    fn request_attachment_unwinds_and_never_detaches_a_borrowed_engine_thread() {
        ATTACHES.set(0);
        DETACHES.set(0);
        EXISTING.set(false);
        let failed: Result<(), ()> = {
            let _attachment = enter();
            Err(())
        };
        assert!(failed.is_err());
        assert_eq!((ATTACHES.get(), DETACHES.get()), (1, 1));
        assert!(std::panic::catch_unwind(|| {
            let _attachment = enter();
            panic!("test native request failure");
        })
        .is_err());
        assert_eq!((ATTACHES.get(), DETACHES.get()), (2, 2));
        EXISTING.set(true);
        drop(enter());
        assert_eq!((ATTACHES.get(), DETACHES.get()), (2, 2));
        EXISTING.set(false);
    }
}

macro_rules! api {
    ($($field:ident:$name:literal:$kind:ty),* $(,)?)=>{
        struct Api {$($field:$kind),*}
        impl Api {
            unsafe fn load(handle:P)->Option<Self>{
                Some(Self {$($field:{let name=CString::new($name).ok()?;let address=dlsym(handle,name.as_ptr());if address.is_null(){return None;}std::mem::transmute::<P,$kind>(address)}),*})
            }
        }
    }
}
api! {
    domain:"il2cpp_domain_get":unsafe extern "C" fn()->P,
    domain_assemblies:"il2cpp_domain_get_assemblies":unsafe extern "C" fn(P,*mut usize)->*const P,
    assembly_image:"il2cpp_assembly_get_image":unsafe extern "C" fn(P)->P,
    image_name:"il2cpp_image_get_name":unsafe extern "C" fn(P)->*const c_char,
    image_count:"il2cpp_image_get_class_count":unsafe extern "C" fn(P)->usize,
    image_class:"il2cpp_image_get_class":unsafe extern "C" fn(P,usize)->P,
    class_name:"il2cpp_class_get_name":unsafe extern "C" fn(P)->*const c_char,
    class_namespace:"il2cpp_class_get_namespace":unsafe extern "C" fn(P)->*const c_char,
    class_parent:"il2cpp_class_get_parent":unsafe extern "C" fn(P)->P,
    class_fields:"il2cpp_class_get_fields":unsafe extern "C" fn(P,*mut P)->P,
    class_methods:"il2cpp_class_get_methods":unsafe extern "C" fn(P,*mut P)->P,
    class_inited:"il2cpp_class_is_inited":unsafe extern "C" fn(P)->bool,
    class_value:"il2cpp_class_is_valuetype":unsafe extern "C" fn(P)->bool,
    class_element:"il2cpp_class_get_element_class":unsafe extern "C" fn(P)->P,
    class_type:"il2cpp_class_get_type":unsafe extern "C" fn(P)->P,
    class_from_type:"il2cpp_class_from_type":unsafe extern "C" fn(P)->P,
    class_value_size:"il2cpp_class_value_size":unsafe extern "C" fn(P,*mut u32)->i32,
    field_name:"il2cpp_field_get_name":unsafe extern "C" fn(P)->*const c_char,
    field_flags:"il2cpp_field_get_flags":unsafe extern "C" fn(P)->i32,
    field_offset:"il2cpp_field_get_offset":unsafe extern "C" fn(P)->usize,
    field_type:"il2cpp_field_get_type":unsafe extern "C" fn(P)->P,
    field_object:"il2cpp_field_get_value_object":unsafe extern "C" fn(P,P)->P,
    method_name:"il2cpp_method_get_name":unsafe extern "C" fn(P)->*const c_char,
    method_count:"il2cpp_method_get_param_count":unsafe extern "C" fn(P)->u32,
    method_param:"il2cpp_method_get_param":unsafe extern "C" fn(P,u32)->P,
    method_return:"il2cpp_method_get_return_type":unsafe extern "C" fn(P)->P,
    method_flags:"il2cpp_method_get_flags":unsafe extern "C" fn(P,*mut u32)->u32,
    method_token:"il2cpp_method_get_token":unsafe extern "C" fn(P)->u32,
    type_name:"il2cpp_type_get_name":unsafe extern "C" fn(P)->*mut c_char,
    free:"il2cpp_free":unsafe extern "C" fn(P),
    object_class:"il2cpp_object_get_class":unsafe extern "C" fn(P)->P,
    unbox:"il2cpp_object_unbox":unsafe extern "C" fn(P)->P,
    string_length:"il2cpp_string_length":unsafe extern "C" fn(P)->i32,
    string_chars:"il2cpp_string_chars":unsafe extern "C" fn(P)->*const u16,
    array_length:"il2cpp_array_length":unsafe extern "C" fn(P)->usize,
    array_header:"il2cpp_array_object_header_size":unsafe extern "C" fn()->usize,
    array_element_size:"il2cpp_array_element_size":unsafe extern "C" fn(P)->i32,
    value_box:"il2cpp_value_box":unsafe extern "C" fn(P,P)->P,
    type_object:"il2cpp_type_get_object":unsafe extern "C" fn(P)->P,
    object_new:"il2cpp_object_new":unsafe extern "C" fn(P)->P,
    string_new:"il2cpp_string_new":unsafe extern "C" fn(*const c_char)->P,
    invoke:"il2cpp_runtime_invoke":unsafe extern "C" fn(P,P,*mut P,*mut P)->P,
    handle_new:"il2cpp_gchandle_new":unsafe extern "C" fn(P,bool)->usize,
    handle_get:"il2cpp_gchandle_get_target":unsafe extern "C" fn(usize)->P,
    handle_free:"il2cpp_gchandle_free":unsafe extern "C" fn(usize),
    attach:"il2cpp_thread_attach":unsafe extern "C" fn(P)->P,
    detach:"il2cpp_thread_detach":unsafe extern "C" fn(P),
    current_thread:"il2cpp_thread_current":unsafe extern "C" fn()->P,
    main_thread:"mono_thread_get_main":unsafe extern "C" fn()->P,
}

/// Internal main-thread reflection facade. No caller-supplied method address is
/// exposed through the wire protocol. Handles belong to this instance and must
/// not be used after it is dropped.
pub(crate) struct MainRuntime {
    runtime: Runtime,
    methods: HashSet<usize>,
}

fn normalized_type(name: &str) -> String {
    name.replace(['/', '+'], ".")
        .replace("`1", "")
        .replace("`2", "")
        .replace("`3", "")
        .replace("`4", "")
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

impl MainRuntime {
    pub(crate) fn borrow(path: &Path) -> Result<Self, String> {
        let runtime = Runtime::open(path).ok_or("Managed runtime is unavailable")?;
        let result = Self {
            runtime,
            methods: HashSet::new(),
        };
        result.require_main()?;
        Ok(result)
    }

    fn require_main(&self) -> Result<(), String> {
        unsafe extern "C" {
            fn pthread_main_np() -> i32;
        }
        let current = unsafe { (self.runtime.api.current_thread)() };
        let main = unsafe { (self.runtime.api.main_thread)() };
        if unsafe { pthread_main_np() } != 1 || current.is_null() || current != main {
            return Err("A verified Unity main thread is required".into());
        }
        Ok(())
    }

    pub(crate) fn class(&self, image: &str, name: &str) -> Result<P, String> {
        self.require_main()?;
        self.runtime
            .find_class(image, name)
            .ok_or_else(|| format!("Class {name} is unavailable"))
    }

    pub(crate) fn object_class(&self, object: P) -> P {
        if object.is_null() {
            ptr::null_mut()
        } else {
            unsafe { (self.runtime.api.object_class)(object) }
        }
    }

    pub(crate) fn class_name(&self, class: P) -> String {
        self.runtime.class_name(class)
    }

    fn game_input_manager(&mut self) -> Result<Option<P>, String> {
        self.require_main()?;
        let resources = self.class("UnityEngine.CoreModule.dll", "UnityEngine.Resources")?;
        let find = self.exact_method(
            resources,
            "FindObjectsOfTypeAll",
            &["System.Type"],
            "UnityEngine.Object[]",
            true,
        )?;
        let manager_class = self.class("FM.Input.dll", "FM.Input.GameInputManager")?;
        let base = self.class("SI.Input.dll", "SI.Input.InputManager")?;
        let kind = self.type_object(manager_class)?;
        let objects = self.invoke(find, ptr::null_mut(), &mut [kind])?;
        if objects.is_null() {
            return Ok(None);
        }
        let handle = self.retain(objects)?;
        let result = (|| {
            let objects = self.object(handle)?;
            let mut found = None;
            for object in self.object_array(objects, 16)? {
                if !object.is_null()
                    && self.derives_from(object, base)?
                    && found.replace(object).is_some()
                {
                    return Err("Game input manager instance is ambiguous".into());
                }
            }
            Ok(found)
        })();
        let _ = self.release(handle);
        result
    }

    /// Acquires FM27's own exclusive-input mode (`GameInputManager::OnExclusiveInputBegin`)
    /// so single-key game shortcuts (`c`, `t`, `Space`, etc.) do not hijack typing
    /// inside our native UI Toolkit page. Returns `Ok(true)` only when this call
    /// transitioned exclusive input from inactive -> active.
    pub(crate) fn try_begin_exclusive_input(&mut self) -> Result<bool, String> {
        let Some(manager) = self.game_input_manager()? else {
            return Ok(false);
        };
        let base = self.class("SI.Input.dll", "SI.Input.InputManager")?;
        let is_active = self.exact_method(
            base,
            "get_IsExclusiveInputActive",
            &[],
            "System.Boolean",
            false,
        )?;
        let active = self.invoke(is_active, manager, &mut [])?;
        if self.value(active).as_bool() == Some(true) {
            return Ok(false);
        }
        let class = self.object_class(manager);
        let begin = self
            .exact_method(class, "OnExclusiveInputBegin", &[], "System.Void", false)
            .or_else(|_| {
                self.exact_method(base, "OnExclusiveInputBegin", &[], "System.Void", false)
            })?;
        let _ = self.invoke(begin, manager, &mut [])?;
        Ok(true)
    }

    pub(crate) fn end_exclusive_input(&mut self) -> Result<(), String> {
        let Some(manager) = self.game_input_manager()? else {
            return Ok(());
        };
        let base = self.class("SI.Input.dll", "SI.Input.InputManager")?;
        let class = self.object_class(manager);
        let end = self
            .exact_method(class, "OnExclusiveInputEnd", &[], "System.Void", false)
            .or_else(|_| {
                self.exact_method(base, "OnExclusiveInputEnd", &[], "System.Void", false)
            })?;
        let _ = self.invoke(end, manager, &mut [])?;
        Ok(())
    }

    pub(crate) fn exact_method(
        &mut self,
        class: P,
        name: &str,
        parameters: &[&str],
        returns: &str,
        is_static: bool,
    ) -> Result<P, String> {
        self.require_main()?;
        if class.is_null() || parameters.len() > 16 {
            return Err("Invalid managed signature".into());
        }
        let mut iterator = ptr::null_mut();
        let mut found = None;
        for _ in 0..2048 {
            let method = unsafe { (self.runtime.api.class_methods)(class, &mut iterator) };
            if method.is_null() {
                break;
            }
            if unsafe { text((self.runtime.api.method_name)(method)) } != name
                || unsafe { (self.runtime.api.method_count)(method) } as usize != parameters.len()
            {
                continue;
            }
            let mut implementation = 0;
            let flags = unsafe { (self.runtime.api.method_flags)(method, &mut implementation) };
            if (flags & 0x10 != 0) != is_static {
                continue;
            }
            let actual_return = self
                .runtime
                .type_name(unsafe { (self.runtime.api.method_return)(method) });
            if normalized_type(&actual_return) != normalized_type(returns) {
                continue;
            }
            let matches = parameters.iter().enumerate().all(|(index, expected)| {
                let actual = self
                    .runtime
                    .type_name(unsafe { (self.runtime.api.method_param)(method, index as u32) });
                normalized_type(&actual) == normalized_type(expected)
            });
            if matches && found.replace(method).is_some() {
                return Err("Ambiguous managed signature".into());
            }
        }
        let method = found.ok_or_else(|| format!("Exact managed method {name} is unavailable"))?;
        self.methods.insert(method as usize);
        Ok(method)
    }

    pub(crate) fn invoke(
        &mut self,
        method: P,
        object: P,
        arguments: &mut [P],
    ) -> Result<P, String> {
        self.require_main()?;
        if !self.methods.contains(&(method as usize))
            || unsafe { (self.runtime.api.method_count)(method) } as usize != arguments.len()
        {
            return Err("Managed invocation was not selected by its exact signature".into());
        }
        let mut exception = ptr::null_mut();
        let result = unsafe {
            (self.runtime.api.invoke)(method, object, arguments.as_mut_ptr(), &mut exception)
        };
        if !exception.is_null() {
            return Err(format!(
                "Managed request raised {}",
                self.class_name(self.object_class(exception))
            ));
        }
        Ok(result)
    }

    pub(crate) fn field(&self, object: P, name: &str) -> Result<P, String> {
        self.require_main()?;
        self.runtime.field(object, name)
    }

    pub(crate) fn value(&mut self, object: P) -> Value {
        self.runtime.value(object)
    }
    pub(crate) fn typed_value(&mut self, object: P) -> Result<Value, String> {
        self.runtime.typed_value(object)
    }
    pub(crate) fn value_size(&self, class: P) -> Result<usize, String> {
        self.require_main()?;
        if class.is_null() || !unsafe { (self.runtime.api.class_value)(class) } {
            return Err("Expected a managed value type".into());
        }
        let mut alignment = 0;
        let size = unsafe { (self.runtime.api.class_value_size)(class, &mut alignment) };
        if !(1..=4096).contains(&size) || alignment == 0 || alignment > 16 {
            return Err("Managed value layout exceeds bounds".into());
        }
        Ok(size as usize)
    }

    /// A value returned by the runtime, passed back to an exact-signature API.
    /// The caller retains its boxed owner across the invocation. This exposes
    /// neither arbitrary addresses nor a guessed managed structure layout.
    pub(crate) fn value_argument(&self, object: P) -> Result<P, String> {
        self.require_main()?;
        self.value_size(self.object_class(object))?;
        let value = unsafe { (self.runtime.api.unbox)(object) };
        if value.is_null() {
            return Err("Managed value cannot be unboxed".into());
        }
        Ok(value)
    }

    pub(crate) fn derives_from(&self, object: P, base: P) -> Result<bool, String> {
        self.require_main()?;
        let mut class = self.object_class(object);
        for _ in 0..64 {
            if class.is_null() {
                return Ok(false);
            }
            if class == base {
                return Ok(true);
            }
            class = unsafe { (self.runtime.api.class_parent)(class) };
        }
        Err("Managed class ancestry exceeds bounds".into())
    }

    pub(crate) fn retain(&mut self, object: P) -> Result<usize, String> {
        self.retain_kind(object, false)
    }
    /// Main-owned pinned handle for the short passive load-transition watch.
    ///Normal handles keep their existing behavior. Cleanup uses the same
    ///tracked owner and handle_free; native callbacks never invoke GC APIs.
    pub(crate) fn retain_pinned(&mut self, object: P) -> Result<usize, String> {
        self.retain_kind(object, true)
    }
    /// Only the verified main owner can mint a pinned handoff lease. Copies
    ///share retirement/deadline; no worker or wire value can renew its pins.
    pub(crate) fn pinned_load_lease(
        &mut self,
        watch: NativeLoadWatch,
        expires: std::time::Instant,
    ) -> Result<NativeLoadLease, String> {
        self.require_main()?;
        NativeLoadLease::new(watch, expires)
    }
    fn retain_kind(&mut self, object: P, pinned: bool) -> Result<usize, String> {
        self.require_main()?;
        if object.is_null() || self.runtime.objects.len() >= 12_000 {
            return Err("Invalid object or managed handle budget reached".into());
        }
        let handle = unsafe { (self.runtime.api.handle_new)(object, pinned) };
        if handle == 0 {
            return Err("Could not retain managed object".into());
        }
        self.runtime.objects.insert(handle);
        Ok(handle)
    }
    pub(crate) fn object(&self, handle: usize) -> Result<P, String> {
        self.require_main()?;
        self.runtime.object(handle)
    }
    pub(crate) fn release(&mut self, handle: usize) -> Result<(), String> {
        self.require_main()?;
        if !self.runtime.objects.remove(&handle) {
            return Err("Unknown managed handle".into());
        }
        unsafe { (self.runtime.api.handle_free)(handle) };
        Ok(())
    }
    pub(crate) fn new_string(&self, value: &str) -> Result<P, String> {
        self.require_main()?;
        let value = CString::new(value).map_err(|_| "Managed string contains NUL")?;
        if value.as_bytes().len() > 4096 {
            return Err("Managed string exceeds bounds".into());
        }
        let object = unsafe { (self.runtime.api.string_new)(value.as_ptr()) };
        if object.is_null() {
            return Err("Could not allocate managed string".into());
        }
        Ok(object)
    }
    pub(crate) fn new_object(&self, class: P) -> Result<P, String> {
        self.require_main()?;
        if class.is_null() {
            return Err("Managed class is unavailable".into());
        }
        let object = unsafe { (self.runtime.api.object_new)(class) };
        if object.is_null() {
            return Err("Could not allocate managed object".into());
        }
        Ok(object)
    }
    pub(crate) fn type_object(&self, class: P) -> Result<P, String> {
        self.require_main()?;
        if class.is_null() {
            return Err("Managed class is unavailable".into());
        }
        let kind = unsafe { (self.runtime.api.class_type)(class) };
        let object = unsafe { (self.runtime.api.type_object)(kind) };
        if object.is_null() {
            return Err("Managed type object is unavailable".into());
        }
        Ok(object)
    }
    pub(crate) fn object_array(&mut self, object: P, limit: usize) -> Result<Vec<P>, String> {
        self.require_main()?;
        if object.is_null() || limit > 4096 {
            return Err("Invalid managed array bound".into());
        }
        let class = self.object_class(object);
        let element = unsafe { (self.runtime.api.class_element)(class) };
        if !self.class_name(class).ends_with("[]")
            || element.is_null()
            || unsafe { (self.runtime.api.class_value)(element) }
            || unsafe { (self.runtime.api.array_element_size)(class) } as usize
                != std::mem::size_of::<P>()
        {
            return Err("Expected a one-dimensional managed reference array".into());
        }
        let count = unsafe { (self.runtime.api.array_length)(object) };
        if count > limit {
            return Err("Managed object array exceeds limit".into());
        }
        (0..count)
            .map(|index| self.runtime.array_item(object, index))
            .collect()
    }
}

/// A native worker must not stay registered with the managed runtime while it
/// waits on a socket. Existing engine threads are borrowed, never detached.
struct ThreadAttachment {
    owned: P,
    detach: unsafe extern "C" fn(P),
}
impl ThreadAttachment {
    fn enter(
        current: unsafe extern "C" fn() -> P,
        domain: unsafe extern "C" fn() -> P,
        attach: unsafe extern "C" fn(P) -> P,
        detach: unsafe extern "C" fn(P),
    ) -> Result<Self, String> {
        let owned = unsafe {
            if !(current)().is_null() {
                ptr::null_mut()
            } else {
                let domain = (domain)();
                if domain.is_null() {
                    return Err("Managed runtime is unavailable".into());
                }
                let thread = (attach)(domain);
                if thread.is_null() {
                    return Err("Could not attach the read-only worker".into());
                }
                thread
            }
        };
        Ok(Self { owned, detach })
    }
}
impl Drop for ThreadAttachment {
    fn drop(&mut self) {
        if !self.owned.is_null() {
            unsafe { (self.detach)(self.owned) };
        }
    }
}

pub struct Runtime {
    api: Api,
    handle: P,
    objects: HashSet<usize>,
}
impl Drop for Runtime {
    fn drop(&mut self) {
        // Handles outlive individual requests, but are released while attached.
        // Drop the attachment before the framework reference is released.
        if !self.objects.is_empty() {
            if let Ok(_attachment) = self.attachment() {
                for object in &self.objects {
                    unsafe { (self.api.handle_free)(*object) };
                }
            }
        }
        unsafe {
            dlclose(self.handle);
        }
    }
}
fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // These strings are provided by the initialized IL2CPP metadata APIs.
    unsafe {
        CStr::from_ptr(pointer)
            .to_string_lossy()
            .chars()
            .take(512)
            .collect()
    }
}
impl Runtime {
    pub fn open(path: &Path) -> Option<Self> {
        let path = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        unsafe {
            // RTLD_NOLOAD prevents this probe from loading a game framework itself.
            let handle = dlopen(path.as_ptr(), 0x1 | 0x10);
            if handle.is_null() {
                return None;
            }
            let Some(api) = Api::load(handle) else {
                dlclose(handle);
                return None;
            };
            let domain = (api.domain)();
            if domain.is_null() {
                dlclose(handle);
                return None;
            }
            Some(Self {
                api,
                handle,
                objects: HashSet::new(),
            })
        }
    }
    fn attachment(&self) -> Result<ThreadAttachment, String> {
        ThreadAttachment::enter(
            self.api.current_thread,
            self.api.domain,
            self.api.attach,
            self.api.detach,
        )
    }
    fn images(&self) -> Vec<P> {
        unsafe {
            let mut count = 0usize;
            let assemblies = (self.api.domain_assemblies)((self.api.domain)(), &mut count);
            if assemblies.is_null() || count > 4096 {
                return Vec::new();
            }
            std::slice::from_raw_parts(assemblies, count)
                .iter()
                .map(|value| (self.api.assembly_image)(*value))
                .filter(|value| !value.is_null())
                .collect()
        }
    }
    pub fn assemblies(&self) -> Result<Value, String> {
        let _attachment = self.attachment()?;
        Ok(json!(self.images().into_iter().map(|image|json!({"name":unsafe{text((self.api.image_name)(image))},"classes":unsafe{(self.api.image_count)(image)}})).collect::<Vec<_>>()))
    }
    fn class_name(&self, class: P) -> String {
        if class.is_null() {
            return String::new();
        }
        unsafe {
            let namespace = text((self.api.class_namespace)(class));
            let name = text((self.api.class_name)(class));
            if namespace.is_empty() {
                name
            } else {
                format!("{namespace}.{name}")
            }
        }
    }
    fn type_name(&self, kind: P) -> String {
        if kind.is_null() {
            return String::new();
        }
        unsafe {
            let pointer = (self.api.type_name)(kind);
            let result = text(pointer);
            if !pointer.is_null() {
                (self.api.free)(pointer.cast());
            }
            result
        }
    }
    fn find_class(&self, image_filter: &str, name: &str) -> Option<P> {
        for image in self.images() {
            if !image_filter.is_empty()
                && !unsafe { text((self.api.image_name)(image)) }.contains(image_filter)
            {
                continue;
            }
            let count = unsafe { (self.api.image_count)(image) };
            if count > 100_000 {
                continue;
            }
            for i in 0..count {
                let class = unsafe { (self.api.image_class)(image, i) };
                if !class.is_null() && self.class_name(class) == name {
                    return Some(class);
                }
            }
        }
        None
    }
    fn fields(&self, mut class: P) -> Vec<P> {
        let mut result = Vec::new();
        for _ in 0..12 {
            if class.is_null() {
                break;
            }
            let mut iterator = ptr::null_mut();
            for _ in 0..512 {
                let field = unsafe { (self.api.class_fields)(class, &mut iterator) };
                if field.is_null() {
                    break;
                }
                result.push(field);
            }
            class = unsafe { (self.api.class_parent)(class) };
        }
        result
    }
    fn metadata(&self, class: P) -> Value {
        let fields=self.fields(class).into_iter().map(|f|unsafe{json!({"name":text((self.api.field_name)(f)),"type":self.type_name((self.api.field_type)(f)),"flags":(self.api.field_flags)(f),"offset":(self.api.field_offset)(f)})}).collect::<Vec<_>>();
        let mut methods = Vec::new();
        let mut iterator = ptr::null_mut();
        for _ in 0..512 {
            let m = unsafe { (self.api.class_methods)(class, &mut iterator) };
            if m.is_null() {
                break;
            }
            let count = unsafe { (self.api.method_count)(m) };
            if count > 32 {
                continue;
            }
            let parameters = (0..count)
                .map(|i| unsafe { self.type_name((self.api.method_param)(m, i)) })
                .collect::<Vec<_>>();
            let mut implementation = 0;
            methods.push(unsafe{json!({"name":text((self.api.method_name)(m)),"parameters":parameters,"returnType":self.type_name((self.api.method_return)(m)),"flags":(self.api.method_flags)(m,&mut implementation)})});
        }
        json!({"name":self.class_name(class),"initialized":unsafe{(self.api.class_inited)(class)},"fields":fields,"methods":methods})
    }
    fn object(&self, handle: usize) -> Result<P, String> {
        if !self.objects.contains(&handle) {
            return Err("Unknown object handle".into());
        }
        let object = unsafe { (self.api.handle_get)(handle) };
        if object.is_null() {
            return Err("Managed object no longer available".into());
        }
        Ok(object)
    }
    fn value(&mut self, object: P) -> Value {
        if object.is_null() {
            return Value::Null;
        }
        let class = unsafe { (self.api.object_class)(object) };
        let name = self.class_name(class);
        unsafe {
            if name == "System.String" {
                let length = (self.api.string_length)(object);
                if !(0..=65536).contains(&length) {
                    return json!({"error":"Invalid string length"});
                }
                let chars = (self.api.string_chars)(object);
                if chars.is_null() {
                    return Value::Null;
                }
                return json!(String::from_utf16_lossy(std::slice::from_raw_parts(
                    chars,
                    length.min(4096) as usize
                )));
            }
            if (self.api.class_value)(class) {
                let pointer = (self.api.unbox)(object);
                if pointer.is_null() {
                    return Value::Null;
                }
                match name.as_str() {
                    "System.Boolean" => {
                        return json!(ptr::read_unaligned(pointer.cast::<u8>()) != 0);
                    }
                    "System.Byte" => return json!(ptr::read_unaligned(pointer.cast::<u8>())),
                    "System.SByte" => return json!(ptr::read_unaligned(pointer.cast::<i8>())),
                    "System.Int16" => return json!(ptr::read_unaligned(pointer.cast::<i16>())),
                    "System.UInt16" | "System.Char" => {
                        return json!(ptr::read_unaligned(pointer.cast::<u16>()));
                    }
                    "System.Int32" => return json!(ptr::read_unaligned(pointer.cast::<i32>())),
                    "System.UInt32" => return json!(ptr::read_unaligned(pointer.cast::<u32>())),
                    "System.Int64" => return json!(ptr::read_unaligned(pointer.cast::<i64>())),
                    "System.UInt64" => return json!(ptr::read_unaligned(pointer.cast::<u64>())),
                    "System.Single" => return json!(ptr::read_unaligned(pointer.cast::<f32>())),
                    "System.Double" => return json!(ptr::read_unaligned(pointer.cast::<f64>())),
                    _ => {}
                }
            }
            if self.objects.len() >= 12_000 {
                return json!({"class":name,"error":"Managed handle budget reached"});
            }
            let handle = (self.api.handle_new)(object, false);
            if handle == 0 {
                return json!({"class":name,"error":"Could not retain managed object"});
            }
            self.objects.insert(handle);
            json!({"class":name,"handle":handle})
        }
    }
    fn inspect_object(&mut self, handle: usize) -> Result<Value, String> {
        let object = self.object(handle)?;
        let class = unsafe { (self.api.object_class)(object) };
        let mut fields = serde_json::Map::new();
        for field in self.fields(class) {
            if unsafe { (self.api.field_flags)(field) } & 0x10 != 0 {
                continue;
            }
            let name = unsafe { text((self.api.field_name)(field)) };
            let value = unsafe { (self.api.field_object)(field, object) };
            fields.insert(name, self.value(value));
        }
        Ok(json!({"class":self.class_name(class),"handle":handle,"fields":fields}))
    }
    fn array(&mut self, handle: usize, start: usize, limit: usize) -> Result<Value, String> {
        let object = self.object(handle)?;
        let class = unsafe { (self.api.object_class)(object) };
        let class_name = self.class_name(class);
        if !class_name.ends_with("[]") {
            return Err("Selected object is not a one-dimensional array".into());
        }
        let length = unsafe { (self.api.array_length)(object) };
        let size = unsafe { (self.api.array_element_size)(class) };
        let header = unsafe { (self.api.array_header)() };
        let element = unsafe { (self.api.class_element)(class) };
        if length > 1_000_000 || size <= 0 || size > 4096 || header > 256 || element.is_null() {
            return Err("Array layout outside bounds".into());
        }
        let is_value = unsafe { (self.api.class_value)(element) };
        let mut values = Vec::new();
        for index in start.min(length)..start.saturating_add(limit.min(500)).min(length) {
            let address = unsafe { object.cast::<u8>().add(header + index * size as usize) };
            let value = if is_value {
                unsafe { (self.api.value_box)(element, address.cast()) }
            } else {
                if size as usize != std::mem::size_of::<P>() {
                    return Err("Reference array stride mismatch".into());
                }
                unsafe { ptr::read_unaligned(address.cast::<P>()) }
            };
            values.push(self.value(value));
        }
        Ok(
            json!({"class":class_name,"length":length,"elementSize":size,"start":start,"values":values}),
        )
    }
    fn field(&self, object: P, name: &str) -> Result<P, String> {
        if object.is_null() {
            return Err(format!("Null object while reading {name}"));
        }
        let class = unsafe { (self.api.object_class)(object) };
        let field = self
            .fields(class)
            .into_iter()
            .find(|field| unsafe {
                text((self.api.field_name)(*field)) == name
                    && (self.api.field_flags)(*field) & 0x10 == 0
            })
            .ok_or_else(|| format!("Field {name} is unavailable on {}", self.class_name(class)))?;
        Ok(unsafe { (self.api.field_object)(field, object) })
    }
    fn number(&mut self, object: P) -> Result<u64, String> {
        if !object.is_null() {
            let class = unsafe { (self.api.object_class)(object) };
            let name = self.class_name(class);
            if !name.starts_with("System.") {
                let storage = self.field(object, "value__")?;
                return self
                    .value(storage)
                    .as_u64()
                    .ok_or_else(|| "Expected integral enum storage".into());
            }
        }
        let value = self.value(object);
        if let Some(value) = value.as_u64() {
            return Ok(value);
        }
        // Enum storage is obtained through metadata, never an assumed offset.
        let field = self.field(object, "value__")?;
        self.value(field)
            .as_u64()
            .ok_or_else(|| "Expected nonnegative integral field".into())
    }
    fn array_item(&self, object: P, index: usize) -> Result<P, String> {
        if object.is_null() {
            return Err("Missing array".into());
        }
        let class = unsafe { (self.api.object_class)(object) };
        if !self.class_name(class).ends_with("[]") {
            return Err("Expected array".into());
        }
        let length = unsafe { (self.api.array_length)(object) };
        let size = unsafe { (self.api.array_element_size)(class) };
        let header = unsafe { (self.api.array_header)() };
        let element = unsafe { (self.api.class_element)(class) };
        if index >= length
            || length > 1_000_000
            || !(1..=4096).contains(&size)
            || header > 256
            || element.is_null()
        {
            return Err("Array index/layout outside bounds".into());
        }
        let address = unsafe { object.cast::<u8>().add(header + index * size as usize) };
        if unsafe { (self.api.class_value)(element) } {
            Ok(unsafe { (self.api.value_box)(element, address.cast()) })
        } else if size as usize == std::mem::size_of::<P>() {
            Ok(unsafe { ptr::read_unaligned(address.cast::<P>()) })
        } else {
            Err("Reference array stride mismatch".into())
        }
    }
    fn list_item(&mut self, object: P, index: usize) -> Result<P, String> {
        let size = self.field(object, "_size")?;
        let size = self.number(size)?;
        if size > 1_000_000 || index as u64 >= size {
            return Err("List index outside current size".into());
        }
        self.array_item(self.field(object, "_items")?, index)
    }
    fn binding_system(&mut self) -> Result<P, String> {
        let class = self
            .find_class("SI.Core.dll", "SI.Core.GameSubsystems")
            .ok_or("Subsystem class unavailable")?;
        if !unsafe { (self.api.class_inited)(class) } {
            return Err("Game subsystems have not initialized".into());
        }
        let field = self
            .fields(class)
            .into_iter()
            .find(|field| unsafe {
                text((self.api.field_name)(*field)) == "s_subsystems"
                    && (self.api.field_flags)(*field) & 0x10 != 0
            })
            .ok_or("Subsystem list unavailable")?;
        let list = unsafe { (self.api.field_object)(field, ptr::null_mut()) };
        let size = self.field(list, "_size")?;
        let size = self.number(size)?.min(4096);
        for index in 0..size as usize {
            let object = self.list_item(list, index)?;
            if !object.is_null()
                && self.class_name(unsafe { (self.api.object_class)(object) })
                    == "SI.Bindable.BindingSubsystem"
            {
                // A strong handle retains the subsystem for the diagnostic session.
                self.value(object);
                return Ok(object);
            }
        }
        Err("Binding subsystem is not running".into())
    }
    fn typed_value(&mut self, object: P) -> Result<Value, String> {
        if object.is_null() {
            return Ok(Value::Null);
        }
        let name = self.class_name(unsafe { (self.api.object_class)(object) });
        if name == "SI.Core.NumericTypedValue" {
            let number = self.field(object, "m_value")?;
            let kind = self.field(number, "<Kind>k__BackingField")?;
            let kind = self.number(kind)?;
            let union = self.field(number, "m_value")?;
            let member = match kind {
                0 => "SignedWhole",
                1 => "UnsignedWhole",
                2 => "FloatingPoint",
                _ => return Ok(Value::Null),
            };
            let value = self.field(union, member)?;
            return Ok(self.value(value));
        }
        if name == "SI.Core.ReferenceTypedValue" || name.starts_with("SI.Core.TypedValue`1") {
            let inner = self.field(object, "m_value")?;
            return Ok(self.value(inner));
        }
        Ok(self.value(object))
    }
    fn list(&mut self, handle: usize, start: usize, limit: usize) -> Result<Value, String> {
        let object = self.object(handle)?;
        let size = self.field(object, "_size")?;
        let size = self.number(size)?;
        if size > 1_000_000 {
            return Err("List size exceeds limit".into());
        }
        let mut values = Vec::new();
        for index in
            start.min(size as usize)..start.saturating_add(limit.min(500)).min(size as usize)
        {
            let item = self.list_item(object, index)?;
            values.push(self.typed_value(item)?);
        }
        Ok(json!({"length":size,"start":start,"values":values}))
    }
    fn context_cache(
        &mut self,
        target: Option<usize>,
        property: &str,
        limit: usize,
    ) -> Result<Value, String> {
        let system = self.binding_system()?;
        let target = target.map(|h| self.object(h)).transpose()?;
        let mapping = self.field(system, "m_contextMapping")?;
        let count = self.field(mapping, "_count")?;
        let count = self.number(count)?;
        if count > 100_000 {
            return Err("Context cache exceeds bounds".into());
        }
        let entries = self.field(mapping, "_entries")?;
        let mut output = Vec::new();
        for index in 0..count as usize {
            let entry = self.array_item(entries, index)?;
            let next = self.field(entry, "next")?;
            if self.value(next).as_i64().is_some_and(|v| v < -1) {
                continue;
            }
            let key = self.field(entry, "key")?;
            let source = self.field(key, "value")?;
            if source.is_null() {
                continue;
            }
            let source = self.field(source, "m_value").unwrap_or(source);
            if let Some(target) = target {
                if source != target {
                    continue;
                }
            }
            let prop = self.field(key, "prop")?;
            let prop = self.value(prop);
            if !property.is_empty() && prop.as_str() != Some(property) {
                continue;
            }
            let value = self.field(entry, "value")?;
            let data_key = self.field(value, "key")?;
            let data_key = self.field(data_key, "m_key")?;
            let data_key = self.number(data_key)?;
            let value = self
                .data_value(system, data_key)
                .unwrap_or_else(|error| json!({"unavailable":error}));
            let source = self.value(source);
            output.push(json!({"property":prop,"source":source,"value":value}));
            if output.len() >= limit.clamp(1, 2000) {
                return Ok(json!({"entries":output,"truncated":true}));
            }
        }
        Ok(json!({"entries":output,"truncated":false}))
    }
    fn data_value(&mut self, system: P, key: u64) -> Result<Value, String> {
        let data = self.field(system, "m_data")?;
        let entry = match self.list_item(data, (key & 0xffff_ffff) as usize) {
            Ok(entry) if !entry.is_null() => entry,
            _ => return Ok(json!({"unavailable":"No cached binding data"})),
        };
        let entry_key = self.field(entry, "key")?;
        let entry_key = self.field(entry_key, "m_key")?;
        if self.number(entry_key)? != key {
            return Ok(json!({"unavailable":"Stale binding data key"}));
        }
        let value = self.field(entry, "m_value")?;
        self.typed_value(value)
    }
    fn node_value(&mut self, system: P, node: P) -> Result<Value, String> {
        let key = self.field(node, "m_dataKey")?;
        let key = self.field(key, "m_key")?;
        let key = self.number(key)?;
        self.data_value(system, key)
    }
    fn bindings(&mut self, prefix: &str, limit: usize, depth: usize) -> Result<Value, String> {
        if prefix.len() > 512 || prefix.split('.').count() > 32 {
            return Err("Binding path exceeds limit".into());
        }
        let system = self.binding_system()?;
        let mut root = self.field(system, "m_root")?;
        let mut resolved = String::new();
        for component in prefix.split('.').filter(|s| !s.is_empty()) {
            let mut node = self.field(root, "m_firstChild")?;
            let mut seen = HashSet::new();
            let mut found = None;
            while !node.is_null() && seen.len() < 20_000 && seen.insert(node as usize) {
                let name = self.field(node, "m_name")?;
                if self.value(name).as_str() == Some(component) {
                    found = Some(node);
                    break;
                }
                node = self.field(node, "m_nextSibling")?;
            }
            root = found.ok_or_else(|| {
                format!("Binding path component {component} is not cached after {resolved}")
            })?;
            if !resolved.is_empty() {
                resolved.push('.');
            }
            resolved.push_str(component);
        }
        let limit = limit.clamp(1, 3000);
        let depth = depth.min(16);
        let mut pending = vec![(root, resolved, 0usize)];
        let mut seen = HashSet::new();
        let mut output = Vec::new();
        while let Some((node, path, level)) = pending.pop() {
            if node.is_null() || !seen.insert(node as usize) {
                continue;
            }
            if output.len() >= limit {
                return Ok(json!({"nodes":output,"truncated":true}));
            }
            let value = self
                .node_value(system, node)
                .unwrap_or_else(|error| json!({"unavailable":error}));
            output.push(json!({"path":path,"value":value}));
            if level >= depth {
                continue;
            }
            let mut child = self.field(node, "m_firstChild")?;
            let mut siblings = HashSet::new();
            while !child.is_null() && siblings.len() < 20_000 && siblings.insert(child as usize) {
                let name = self.field(child, "m_name")?;
                let name = self
                    .value(name)
                    .as_str()
                    .ok_or("Binding node name is not a string")?
                    .to_owned();
                let child_path = if path.is_empty() {
                    name
                } else {
                    format!("{path}.{name}")
                };
                if child_path.len() <= 1024 {
                    pending.push((child, child_path, level + 1));
                }
                child = self.field(child, "m_nextSibling")?;
            }
        }
        Ok(json!({"nodes":output,"truncated":false}))
    }
    pub fn request(&mut self, request: &Value) -> Result<Value, String> {
        if request.get("method").and_then(Value::as_str) == Some("engineProof") {
            if request.as_object().is_none_or(|object| {
                object
                    .keys()
                    .any(|key| !["method", "id", "token"].contains(&key.as_str()))
            }) {
                return Err("Engine proof does not accept targets, fields or write actions".into());
            }
            return crate::engine_queue::proof(
                crate::record_resolver::VerifiedNativeImage::current()?,
            );
        }
        if request.get("method").and_then(Value::as_str) == Some("gameEdit") {
            return prefetch::dispatch_game_edit(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("ribbonStatus") {
            return Ok(crate::ribbon::status());
        }
        // Prefetch owns a separate main-thread facade. Never keep this worker
        // attached while waiting for a main-queue reply.
        if request.get("method").and_then(Value::as_str) == Some("prefetchProbe") {
            return prefetch::dispatch(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("tacticProbe") {
            return prefetch::tactic_probe(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("staffSnapshot") {
            return prefetch::staff_snapshot(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("financeSnapshot") {
            return prefetch::finance_snapshot(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("staffEdit") {
            return prefetch::staff_edit(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("tacticSnapshot") {
            return prefetch::tactic_snapshot(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("tacticCatalog") {
            return prefetch::tactic_catalog(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("tacticWriteReadiness") {
            return prefetch::tactic_write_readiness(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("tacticEdit") {
            return prefetch::tactic_edit(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("contextProbe") {
            return prefetch::context_probe(request);
        }
        if request.get("method").and_then(Value::as_str) == Some("capture") {
            return prefetch::capture_current_team();
        }
        if request.get("method").and_then(Value::as_str) == Some("recordProbe") {
            use sha2::{Digest, Sha256};
            use std::io::Read;
            // This candidate layout also depends on the native database code;
            // the existing GameAssembly/session gate alone is insufficient.
            let executable =
                std::env::current_exe().map_err(|_| "Game executable is unavailable")?;
            let plugin = executable
                .parent()
                .and_then(Path::parent)
                .ok_or("Invalid game bundle path")?
                .join("PlugIns/game_plugin.bundle/Contents/MacOS/game_plugin");
            let file =
                std::fs::File::open(&plugin).map_err(|_| "Native game image is unavailable")?;
            let size = file
                .metadata()
                .map_err(|_| "Native game image metadata is unavailable")?
                .len();
            if size != 193_975_920 {
                return Err(
                    "Native game image size does not match the record diagnostic layout".into(),
                );
            }
            let mut input = file.take(size + 1);
            let mut hash = Sha256::new();
            let mut buffer = [0u8; 64 * 1024];
            let mut read = 0u64;
            loop {
                let count = input
                    .read(&mut buffer)
                    .map_err(|_| "Cannot verify native game image")?;
                if count == 0 {
                    break;
                }
                read += count as u64;
                hash.update(&buffer[..count]);
            }
            let native_hash = hash
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            if read != size
                || native_hash != "eaaecdabeedb9fa6085b63e9709bc62ef1386e1e6346454a2d4c18fe4409e790"
            {
                return Err("Native game image does not match the record diagnostic layout".into());
            }
            // All targets come from a fresh internal game read. The private
            // request cannot supply a PID, pointer, UID list, layout or budget.
            // Keep this worker detached while reading its own native tables.
            let anchor = prefetch::diagnostic_anchor()?;
            let roster = prefetch::capture_current_team()?;
            if anchor != prefetch::diagnostic_anchor()? {
                return Err("Game context changed before record diagnostics".into());
            }
            let sources = prefetch::diagnostic_sources()?;
            if sources.get("anchor") != Some(&anchor) {
                return Err("Current-team database references changed before diagnosis".into());
            }
            let sources = sources
                .get("players")
                .and_then(Value::as_array)
                .filter(|sources| sources.len() <= 128)
                .ok_or("Invalid internal database reference list")?;
            let mut indices = std::collections::BTreeMap::new();
            for source in sources {
                let uid = source
                    .get("id")
                    .and_then(Value::as_u64)
                    .and_then(|uid| u32::try_from(uid).ok())
                    .filter(|uid| *uid > 0)
                    .ok_or("Invalid internal reference UID")?;
                let index = source
                    .get("index")
                    .and_then(Value::as_u64)
                    .and_then(|index| u32::try_from(index).ok())
                    .filter(|index| *index <= 0x7fffff)
                    .ok_or("Invalid internal database index")?;
                if indices.insert(uid, index).is_some() {
                    return Err("Duplicate internal reference UID".into());
                }
            }
            let players = roster
                .get("players")
                .and_then(Value::as_array)
                .filter(|players| !players.is_empty() && players.len() <= 128)
                .ok_or("The record diagnostic needs 1-128 current-team players")?;
            let observed = players
                .iter()
                .map(|player| {
                    let uid = player
                        .get("id")
                        .and_then(Value::as_u64)
                        .and_then(|id| u32::try_from(id).ok())
                        .filter(|id| *id > 0)
                        .ok_or("Invalid record diagnostic player identity")?;
                    let condition = match player.get("condition").filter(|value| !value.is_null()) {
                        None => None,
                        Some(value) => Some(
                            value
                                .as_u64()
                                .filter(|condition| *condition <= 100)
                                .ok_or("Invalid record diagnostic condition")?
                                as u8,
                        ),
                    };
                    let index = indices
                        .remove(&uid)
                        .ok_or("A freshly captured UID has no matching database reference")?;
                    Ok(crate::record_resolver::ObservedPlayer {
                        uid,
                        index,
                        condition,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            if !indices.is_empty() {
                return Err(
                    "The internal database reference list does not match the captured roster"
                        .into(),
                );
            }
            let report = crate::record_resolver::resolve(&plugin, &observed)?;
            if anchor != prefetch::diagnostic_anchor()? {
                return Err(
                    "Game context changed during record diagnostics; candidates discarded".into(),
                );
            }
            let mut report =
                serde_json::to_value(report).map_err(|_| "Cannot encode record diagnostics")?;
            report["anchorsUnchanged"] = json!(true);
            report["loadStamp"] = anchor.get("loadStamp").cloned().unwrap_or(Value::Null);
            report["callerVerifiedGameImage"] = json!(true);
            report["nativePluginSha256"] = json!(native_hash);
            report["capturedAt"] = roster.get("capturedAt").cloned().unwrap_or(Value::Null);
            // Never forward the internal roster or turn candidates into an
            // authenticated snapshot/gameplay write capability.
            return Ok(report);
        }
        if request.get("method").and_then(Value::as_str) == Some("release") {
            prefetch::cancel_on_release()?;
        }
        let _attachment = self.attachment()?;
        let string = |key: &str| request.get(key).and_then(Value::as_str).unwrap_or("");
        let handle = || {
            request
                .get("handle")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .ok_or_else(|| "Invalid handle".to_owned())
        };
        match string("method") {
            "typed" => {
                let object = self.object(handle()?)?;
                self.typed_value(object)
            }
            "list" => self.list(
                handle()?,
                request.get("start").and_then(Value::as_u64).unwrap_or(0) as usize,
                request
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(100)
                    .min(500) as usize,
            ),
            "contexts" => self.context_cache(
                request
                    .get("handle")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok()),
                string("property"),
                request
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(100)
                    .min(2000) as usize,
            ),
            "bindings" => self.bindings(
                string("prefix"),
                request
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(100)
                    .min(3000) as usize,
                request
                    .get("depth")
                    .and_then(Value::as_u64)
                    .unwrap_or(2)
                    .min(16) as usize,
            ),
            "classes" => {
                let image_filter = string("image");
                let filter = string("filter");
                let mut result = Vec::new();
                for image in self.images() {
                    let image_name = unsafe { text((self.api.image_name)(image)) };
                    if !image_filter.is_empty() && !image_name.contains(image_filter) {
                        continue;
                    }
                    let count = unsafe { (self.api.image_count)(image) };
                    if count > 100_000 {
                        continue;
                    }
                    for i in 0..count {
                        let class = unsafe { (self.api.image_class)(image, i) };
                        let name = self.class_name(class);
                        if name.contains(filter) {
                            result.push(json!({"class":name,"image":image_name}));
                            if result.len() >= 500 {
                                return Ok(json!({"truncated":true,"classes":result}));
                            }
                        }
                    }
                }
                Ok(json!({"truncated":false,"classes":result}))
            }
            "class" => {
                let class = self
                    .find_class(string("image"), string("class"))
                    .ok_or("Class not found")?;
                Ok(self.metadata(class))
            }
            "static" => {
                let class = self
                    .find_class(string("image"), string("class"))
                    .ok_or("Class not found")?;
                if !unsafe { (self.api.class_inited)(class) } {
                    return Err(
                        "Class is not initialized; static constructor will not be forced".into(),
                    );
                }
                let field = self
                    .fields(class)
                    .into_iter()
                    .find(|field| unsafe { text((self.api.field_name)(*field)) } == string("field"))
                    .ok_or("Field not found")?;
                if unsafe { (self.api.field_flags)(field) } & 0x10 == 0 {
                    return Err("Not a static field".into());
                }
                let value = unsafe { (self.api.field_object)(field, ptr::null_mut()) };
                Ok(self.value(value))
            }
            "object" => self.inspect_object(
                request
                    .get("handle")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or("Invalid handle")?,
            ),
            "array" => self.array(
                request
                    .get("handle")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or("Invalid handle")?,
                request.get("start").and_then(Value::as_u64).unwrap_or(0) as usize,
                request.get("limit").and_then(Value::as_u64).unwrap_or(100) as usize,
            ),
            "release" => {
                let count = self.objects.len();
                unsafe {
                    for handle in self.objects.drain() {
                        (self.api.handle_free)(handle);
                    }
                }
                Ok(json!({"released":count}))
            }
            _ => Err("Unsupported read-only diagnostic request".into()),
        }
    }
}
