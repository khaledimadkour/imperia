pub mod plugin_abi {
    //! Version 1 ABI for trusted, in-process native modules.
    //!
    //! The ABI uses fixed-layout records, byte slices, opaque handles, and
    //! function pointers. Pointers to borrowed byte slices and ABI values are
    //! valid only during the callback where they are supplied. Handles are
    //! owned by the host and remain valid across calls of the same plugin
    //! until released (or until the plugin/session is dropped). Plugins run
    //! with host process privileges and are not sandboxed. Rust plugins should
    //! use `C-unwind` callbacks so the host can catch panics; foreign
    //! exceptions must be caught inside the plugin.
    //!
    //! Export `imperia_plugin_v1` returning a static [`PluginDescriptor`].
    //! Its registration callback adds functions to one root module. A
    //! `Value` parameter accepts any Imperia value; non-scalars cross the ABI
    //! as handles. `Foreign` values are the supported way to keep
    //! plugin-owned resources in Imperia.
    //!
    //! ABI v1 is additive: new fields are appended to [`HostApi`] and
    //! [`PluginDescriptor`] without moving existing fields. Producers must
    //! set `struct_size` to the size of their record, and consumers must
    //! reject records smaller than the base v1 layout while only reading
    //! appended fields when `struct_size` covers them. [`ABI_VERSION`] changes
    //! only for breaking layout or semantic changes. Callers may use
    //! [`PLUGIN_DESCRIPTOR_V1_SIZE`] and [`HOST_API_V1_SIZE`] for version-1
    //! layout checks.

    use std::ffi::c_void;

    pub const ABI_VERSION: u32 = 1;

    pub mod value_tag {
        pub const VOID: u32 = 0;
        pub const BOOL: u32 = 1;
        pub const INT: u32 = 2;
        pub const FLOAT: u32 = 3;
        pub const STRING: u32 = 4;
        pub const CHAR: u32 = 5;
        pub const HANDLE: u32 = 6;
    }

    pub mod type_tag {
        pub const VOID: u32 = 0;
        pub const BOOL: u32 = 1;
        pub const INT: u32 = 2;
        pub const FLOAT: u32 = 3;
        pub const STRING: u32 = 4;
        pub const CHAR: u32 = 5;
        pub const FOREIGN: u32 = 6;
        pub const VALUE: u32 = 7;
    }

    /// A borrowed byte slice. The receiver copies it before the callback ends.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct AbiSlice {
        pub data: *const u8,
        pub len: usize,
    }

    /// A scalar value or an opaque host handle.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct AbiValue {
        pub tag: u32,
        pub flags: u32,
        pub integer: i64,
        pub float: f64,
        pub bytes: *const u8,
        pub bytes_len: usize,
        pub handle: u64,
    }

    impl AbiValue {
        pub const fn void() -> Self {
            Self {
                tag: value_tag::VOID,
                flags: 0,
                integer: 0,
                float: 0.0,
                bytes: std::ptr::null(),
                bytes_len: 0,
                handle: 0,
            }
        }
    }

    /// Plugins must return status codes, not unwind across this boundary.
    pub type PluginFunction = unsafe extern "C-unwind" fn(
        user_data: *mut c_void,
        host: *const HostApi,
        context: *mut c_void,
        arguments: *const AbiValue,
        argument_count: usize,
        result: *mut AbiValue,
    ) -> i32;

    /// Called when the last Imperia reference to a plugin-owned foreign value drops.
    pub type PluginDrop = unsafe extern "C-unwind" fn(value: *mut c_void);

    pub type RegisterFunction = unsafe extern "C-unwind" fn(
        context: *mut c_void,
        name: AbiSlice,
        parameter_types: *const u32,
        parameter_count: usize,
        return_type: u32,
        function: Option<PluginFunction>,
        user_data: *mut c_void,
    ) -> i32;

    pub type CallValue = unsafe extern "C-unwind" fn(
        context: *mut c_void,
        callable_handle: u64,
        arguments: *const AbiValue,
        argument_count: usize,
        result: *mut AbiValue,
    ) -> i32;

    /// Ownership transfers to the host only when this call returns status 0.
    pub type MakeForeign = unsafe extern "C-unwind" fn(
        context: *mut c_void,
        value: *mut c_void,
        drop: Option<PluginDrop>,
        handle: *mut u64,
    ) -> i32;

    /// The returned pointer is borrowed until the current plugin callback ends.
    pub type ForeignPointer = unsafe extern "C-unwind" fn(
        context: *mut c_void,
        handle: u64,
        value: *mut *mut c_void,
    ) -> i32;

    pub type ReportError =
        unsafe extern "C-unwind" fn(context: *mut c_void, message: AbiSlice) -> i32;

    /// Releases a persistent host handle. Releasing an unknown or already
    /// released handle returns a non-zero status.
    pub type ReleaseHandle =
        unsafe extern "C-unwind" fn(context: *mut c_void, handle: u64) -> i32;

    /// Symbol indices belong to the current interpreter and are not persistent IDs.
    pub type Intern =
        unsafe extern "C-unwind" fn(context: *mut c_void, text: AbiSlice, symbol: *mut u32) -> i32;

    #[repr(C)]
    pub struct HostApi {
        pub abi_version: u32,
        pub struct_size: u32,
        pub register_function: Option<RegisterFunction>,
        pub call_value: Option<CallValue>,
        pub make_foreign: Option<MakeForeign>,
        pub foreign_pointer: Option<ForeignPointer>,
        pub report_error: Option<ReportError>,
        pub intern: Option<Intern>,
        /// Appended in a compatible v1 extension. Check `struct_size` before
        /// reading this field from a host compiled by an older version.
        pub release_handle: Option<ReleaseHandle>,
    }

    pub type PluginRegister =
        unsafe extern "C-unwind" fn(host: *const HostApi, context: *mut c_void) -> i32;

    #[repr(C)]
    pub struct PluginDescriptor {
        pub abi_version: u32,
        pub struct_size: u32,
        pub name: AbiSlice,
        pub register: Option<PluginRegister>,
    }

    /// Export `imperia_plugin_v1` with this signature from a shared library.
    pub type PluginEntry = unsafe extern "C-unwind" fn() -> *const PluginDescriptor;

    /// Size of the original, unextended v1 host API record. Plugins should
    /// reject hosts whose `struct_size` is smaller than this.
    pub const HOST_API_V1_SIZE: usize =
        std::mem::offset_of!(HostApi, intern) + std::mem::size_of::<Option<Intern>>();

    /// Size of the original, unextended v1 plugin descriptor. Hosts accept
    /// descriptors at least this large for `ABI_VERSION == 1`.
    pub const PLUGIN_DESCRIPTOR_V1_SIZE: usize =
        std::mem::offset_of!(PluginDescriptor, register)
            + std::mem::size_of::<Option<PluginRegister>>();

    impl HostApi {
        /// Reports whether the host supplied at least the v1 base fields.
        pub fn has_v1_layout(&self) -> bool {
            self.abi_version == ABI_VERSION && self.struct_size as usize >= HOST_API_V1_SIZE
        }

        /// Reports whether an appended field at `offset` is present in the
        /// host's `struct_size`.
        pub fn has_field_at(&self, offset: usize, size: usize) -> bool {
            self.struct_size as usize >= offset.saturating_add(size)
        }
    }

    impl PluginDescriptor {
        /// Reports whether this descriptor supplies at least the v1 layout.
        pub fn has_v1_layout(&self) -> bool {
            self.abi_version == ABI_VERSION
                && self.struct_size as usize >= PLUGIN_DESCRIPTOR_V1_SIZE
        }
    }
}

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    rc::Rc,
    slice,
};

use libloading::Library;
use ordered_float::OrderedFloat;

use crate::{
    datatype::{DataType, PrimitiveDataType},
    error::{Diagnostic, ExecOutcome},
    interner::SharedInterner,
    interpreter::Interpreter,
    native::{Module, NativeCallError},
    plugin_abi::{
        AbiSlice, AbiValue, HostApi, PluginDescriptor, PluginEntry, PluginFunction, value_tag,
    },
    token::{ForeignValue, Object, Token},
    token_type::TokenType,
};

const MAX_ABI_BYTES: usize = 16 * 1024 * 1024;
const MAX_ABI_ITEMS: usize = 4096;
const MAX_PARAMETERS: usize = 128;
const MAX_PERSISTENT_HANDLES: usize = 1 << 20;
const ABI_ENTRY_SYMBOL: &[u8] = b"imperia_plugin_v1\0";

pub(crate) type LibraryHandle = Rc<Library>;

pub(crate) struct LoadedPlugin {
    pub(crate) module: Module,
    pub(crate) library: LibraryHandle,
}

type HostHandles = Rc<RefCell<HostHandleTable>>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct HandleIdentity {
    kind: u8,
    pointer: usize,
}

struct HostHandleEntry {
    value: Object,
    identity: Option<HandleIdentity>,
}

#[derive(Default)]
struct HostHandleTable {
    entries: Vec<Option<HostHandleEntry>>,
    identities: HashMap<HandleIdentity, u64>,
    free: Vec<usize>,
}

impl HostHandleTable {
    fn insert(&mut self, value: Object) -> Result<u64, String> {
        let identity = object_identity(&value);
        if let Some(identity) = identity
            && let Some(handle) = self.identities.get(&identity).copied()
        {
            if self.get(handle).is_some() {
                return Ok(handle);
            }
            self.identities.remove(&identity);
        }
        let index = if let Some(index) = self.free.pop() {
            index
        } else {
            if self.entries.len() >= MAX_PERSISTENT_HANDLES {
                return Err("Native plugin host handle table overflowed.".to_string());
            }
            self.entries.push(None);
            self.entries.len() - 1
        };
        let handle = u64::try_from(index + 1)
            .map_err(|_| "Native plugin handle table overflowed.".to_string())?;
        self.entries[index] = Some(HostHandleEntry { value, identity });
        if let Some(identity) = identity {
            self.identities.insert(identity, handle);
        }
        Ok(handle)
    }

    fn get(&self, handle: u64) -> Option<&Object> {
        let index = usize::try_from(handle).ok()?.checked_sub(1)?;
        self.entries.get(index)?.as_ref().map(|entry| &entry.value)
    }

    fn release(&mut self, handle: u64) -> Result<(), String> {
        let index = usize::try_from(handle)
            .ok()
            .and_then(|handle| handle.checked_sub(1))
            .ok_or_else(|| "release_handle received an invalid host handle.".to_string())?;
        let entry = self
            .entries
            .get_mut(index)
            .and_then(Option::take)
            .ok_or_else(|| {
                "release_handle received an unknown or released host handle.".to_string()
            })?;
        if let Some(identity) = entry.identity
            && self.identities.get(&identity) == Some(&handle)
        {
            self.identities.remove(&identity);
        }
        self.free.push(index);
        Ok(())
    }
}

fn object_identity(value: &Object) -> Option<HandleIdentity> {
    let (kind, pointer) = match value {
        Object::Foreign(value) => (1, value.identity()),
        Object::Callable(value) => (2, value.identity()),
        Object::Array(value) => (3, Rc::as_ptr(value) as *const () as usize),
        Object::Tuple(value) => (4, Rc::as_ptr(value) as *const () as usize),
        Object::Map(value) => (5, Rc::as_ptr(value) as *const () as usize),
        Object::EnumType(value) => (6, Rc::as_ptr(value) as *const () as usize),
        Object::EnumValue(value) => (7, Rc::as_ptr(value) as *const () as usize),
        _ => return None,
    };
    Some(HandleIdentity { kind, pointer })
}

fn new_handle_table() -> HostHandles {
    Rc::new(RefCell::new(HostHandleTable::default()))
}

struct RegistrationContext {
    module: Module,
    registered_functions: HashSet<String>,
    handles: HostHandles,
    error: Option<String>,
}

struct PluginCallContext {
    interpreter: *mut Interpreter,
    handles: HostHandles,
    string_buffers: Vec<Vec<u8>>,
    error: Option<String>,
    diagnostic: Option<Diagnostic>,
}

/// Describes why plugin discovery rejected a candidate library. When the
/// descriptor's name could still be read, `name` lets callers attach the
/// error to the module the script tried to invoke.
pub(crate) struct ProbeError {
    pub(crate) name: Option<String>,
    pub(crate) message: String,
}

#[derive(Clone, Copy)]
enum HostPhase {
    Register(*mut RegistrationContext),
    Call(*mut PluginCallContext),
}

struct HostContext {
    phase: HostPhase,
    interner: SharedInterner,
    library: LibraryHandle,
}

static HOST_API: HostApi = HostApi {
    abi_version: plugin_abi::ABI_VERSION,
    struct_size: std::mem::size_of::<HostApi>() as u32,
    register_function: Some(host_register_function),
    call_value: Some(host_call_value),
    make_foreign: Some(host_make_foreign),
    foreign_pointer: Some(host_foreign_pointer),
    report_error: Some(host_report_error),
    intern: Some(host_intern),
    release_handle: Some(host_release_handle),
};

struct PluginForeignHandle {
    value: *mut c_void,
    drop: Option<plugin_abi::PluginDrop>,
    _library: LibraryHandle,
}

impl Drop for PluginForeignHandle {
    fn drop(&mut self) {
        let Some(drop) = self.drop else {
            return;
        };
        if catch_unwind(AssertUnwindSafe(|| unsafe { drop(self.value) })).is_err() {
            eprintln!("native plugin foreign-value destructor panicked");
        }
    }
}

/// Reads a plugin descriptor without invoking its registration callback.
/// Used by lazy discovery to match a library to the module a script invoked.
pub(crate) fn probe(path: &Path) -> Result<String, ProbeError> {
    let bare_error = |message: String| ProbeError {
        name: None,
        message,
    };
    let library = unsafe { Library::new(path) }.map_err(|error| {
        bare_error(format!(
            "Cannot load native plugin '{}': {error}",
            path.display()
        ))
    })?;
    let entry = unsafe { library.get::<PluginEntry>(ABI_ENTRY_SYMBOL) }.map_err(|error| {
        bare_error(format!(
            "Plugin '{}' has no v1 entry point: {error}",
            path.display()
        ))
    })?;
    let descriptor_ptr = catch_unwind(AssertUnwindSafe(|| unsafe { entry() }))
        .map_err(|_| bare_error("Native plugin entry point panicked.".to_string()))?;
    if descriptor_ptr.is_null() {
        return Err(bare_error(
            "Native plugin returned a null descriptor.".to_string(),
        ));
    }
    let descriptor = unsafe { &*descriptor_ptr };
    // Do not read fields beyond the base layout until the record size and
    // ABI version have been validated.
    if let Err(message) = validate_descriptor(descriptor) {
        return Err(ProbeError { name: None, message });
    }
    let name = copy_abi_string(descriptor.name)
        .ok()
        .filter(|name| !name.trim().is_empty() && !name.contains('.'));
    let name = name.ok_or_else(|| ProbeError {
        name: None,
        message: "Native plugin name must be non-empty and contain no dots.".to_string(),
    })?;
    Ok(name)
}

pub(crate) fn load(path: &Path, interner: SharedInterner) -> Result<LoadedPlugin, String> {
    let library = Rc::new(
        unsafe { Library::new(path) }
            .map_err(|error| format!("Cannot load native plugin '{}': {error}", path.display()))?,
    );

    let entry = unsafe { library.get::<PluginEntry>(ABI_ENTRY_SYMBOL) }
        .map_err(|error| format!("Plugin '{}' has no v1 entry point: {error}", path.display()))?;
    let descriptor_ptr = catch_unwind(AssertUnwindSafe(|| unsafe { entry() }))
        .map_err(|_| "Native plugin entry point panicked.".to_string())?;
    if descriptor_ptr.is_null() {
        return Err("Native plugin returned a null descriptor.".to_string());
    }
    let descriptor = unsafe { &*descriptor_ptr };
    validate_descriptor(descriptor)?;
    let name = copy_abi_string(descriptor.name)?;
    if name.trim().is_empty() || name.contains('.') {
        return Err("Native plugin name must be non-empty and contain no dots.".to_string());
    }
    let register = descriptor
        .register
        .ok_or_else(|| "Native plugin descriptor has no register callback.".to_string())?;

    let mut registration = RegistrationContext {
        module: Module::new(&name),
        registered_functions: HashSet::new(),
        handles: new_handle_table(),
        error: None,
    };
    let mut context = HostContext {
        phase: HostPhase::Register(&mut registration),
        interner,
        library: Rc::clone(&library),
    };
    let status = catch_unwind(AssertUnwindSafe(|| unsafe {
        register(&HOST_API, &mut context as *mut HostContext as *mut c_void)
    }))
    .map_err(|_| "Native plugin registration callback panicked.".to_string())?;
    if status != 0 {
        return Err(registration.error.unwrap_or_else(|| {
            format!("Native plugin registration failed with status {status}.")
        }));
    }

    Ok(LoadedPlugin {
        module: registration.module,
        library,
    })
}

fn validate_descriptor(descriptor: &PluginDescriptor) -> Result<(), String> {
    if descriptor.abi_version != plugin_abi::ABI_VERSION {
        return Err(format!(
            "Unsupported native plugin ABI version {} (host supports {}).",
            descriptor.abi_version,
            plugin_abi::ABI_VERSION
        ));
    }
    if (descriptor.struct_size as usize) < plugin_abi::PLUGIN_DESCRIPTOR_V1_SIZE {
        return Err("Native plugin descriptor is smaller than the v1 descriptor.".to_string());
    }
    Ok(())
}

fn type_datatype(tag: u32) -> Result<DataType, String> {
    let (name, token_type, primitive) = match tag {
        plugin_abi::type_tag::VOID => ("Void", TokenType::Void, PrimitiveDataType::Void),
        plugin_abi::type_tag::BOOL => ("Bool", TokenType::Bool, PrimitiveDataType::Bool),
        plugin_abi::type_tag::INT => ("Int", TokenType::Int, PrimitiveDataType::Int64),
        plugin_abi::type_tag::FLOAT => ("Float64", TokenType::Float64, PrimitiveDataType::Float64),
        plugin_abi::type_tag::STRING => ("Str", TokenType::Str, PrimitiveDataType::Str),
        plugin_abi::type_tag::CHAR => ("Char", TokenType::CharTerm, PrimitiveDataType::Char),
        plugin_abi::type_tag::FOREIGN => (
            "Foreign",
            TokenType::ForeignTerm,
            PrimitiveDataType::Foreign,
        ),
        plugin_abi::type_tag::VALUE => ("Value", TokenType::ValueTerm, PrimitiveDataType::Value),
        _ => return Err(format!("Unsupported native plugin type tag {tag}.")),
    };
    Ok(DataType::Primitive(
        Token::new(token_type, name.to_string(), None, 0),
        primitive,
    ))
}

struct PluginFunctionBinding {
    library: LibraryHandle,
    handles: HostHandles,
    function: PluginFunction,
    user_data: *mut c_void,
    parameter_types: Vec<u32>,
    return_type: u32,
}

fn invoke_plugin_function(
    interpreter: &mut Interpreter,
    binding: &PluginFunctionBinding,
    arguments: Vec<Object>,
) -> Result<Object, NativeCallError> {
    if arguments.len() != binding.parameter_types.len() {
        return Err(format!(
            "Native plugin expected {} argument(s), got {}.",
            binding.parameter_types.len(),
            arguments.len()
        )
        .into());
    }

    let mut call = PluginCallContext {
        interpreter,
        handles: Rc::clone(&binding.handles),
        string_buffers: Vec::new(),
        error: None,
        diagnostic: None,
    };
    let abi_arguments = arguments
        .iter()
        .zip(&binding.parameter_types)
        .map(|(value, expected)| encode_argument(&mut call, value, *expected))
        .collect::<Result<Vec<_>, _>>()?;
    let mut host_context = HostContext {
        phase: HostPhase::Call(&mut call),
        interner: interpreter.interner(),
        library: Rc::clone(&binding.library),
    };
    let mut result = AbiValue::void();
    let status = catch_unwind(AssertUnwindSafe(|| unsafe {
        (binding.function)(
            binding.user_data,
            &HOST_API,
            &mut host_context as *mut HostContext as *mut c_void,
            abi_arguments.as_ptr(),
            abi_arguments.len(),
            &mut result,
        )
    }))
    .map_err(|_| NativeCallError::Message("Native plugin function panicked.".to_string()))?;

    if let Some(diagnostic) = call.diagnostic.take() {
        return Err(NativeCallError::Diagnostic(diagnostic));
    }
    if status != 0 {
        return Err(NativeCallError::Message(call.error.unwrap_or_else(|| {
            format!("Native plugin function failed with status {status}.")
        })));
    }
    if let Some(error) = call.error {
        return Err(NativeCallError::Message(error));
    }

    let value = decode_value(&mut call, result).map_err(NativeCallError::Message)?;
    validate_return_type(&value, binding.return_type).map_err(NativeCallError::Message)?;
    Ok(value)
}

fn encode_argument(
    context: &mut PluginCallContext,
    value: &Object,
    expected_type: u32,
) -> Result<AbiValue, String> {
    let invalid = || format!("Native plugin argument does not match ABI type tag {expected_type}.");
    let abi_value = match expected_type {
        plugin_abi::type_tag::VALUE => encode_any(context, value)?,
        plugin_abi::type_tag::VOID if matches!(value, Object::Void) => AbiValue::void(),
        plugin_abi::type_tag::BOOL => match value {
            Object::Boolean(value) => integer_value(value_tag::BOOL, i64::from(*value)),
            _ => return Err(invalid()),
        },
        plugin_abi::type_tag::INT => {
            let value = match value {
                Object::Integer(value) => *value,
                Object::Float(value) => value.into_inner() as i64,
                Object::Char(value) => *value as u32 as i64,
                Object::Boolean(value) => i64::from(*value),
                _ => return Err(invalid()),
            };
            integer_value(value_tag::INT, value)
        }
        plugin_abi::type_tag::FLOAT => match value {
            Object::Float(value) => float_value(value.into_inner()),
            Object::Integer(value) => float_value(*value as f64),
            _ => return Err(invalid()),
        },
        plugin_abi::type_tag::STRING => match value {
            Object::String(value) => buffered_string(context, value.as_bytes()),
            Object::Char(value) => {
                let mut encoded = [0; 4];
                buffered_string(context, value.encode_utf8(&mut encoded).as_bytes())
            }
            _ => return Err(invalid()),
        },
        plugin_abi::type_tag::CHAR => {
            let value = match value {
                Object::Char(value) => *value,
                Object::String(value) if value.chars().count() == 1 => {
                    value.chars().next().expect("single-character string")
                }
                _ => return Err(invalid()),
            };
            integer_value(value_tag::CHAR, value as u32 as i64)
        }
        plugin_abi::type_tag::FOREIGN if matches!(value, Object::Foreign(_)) => {
            encode_handle(context, value.clone())?
        }
        _ => return Err(invalid()),
    };
    Ok(abi_value)
}

fn encode_any(context: &mut PluginCallContext, value: &Object) -> Result<AbiValue, String> {
    Ok(match value {
        Object::Void => AbiValue::void(),
        Object::Boolean(value) => integer_value(value_tag::BOOL, i64::from(*value)),
        Object::Integer(value) => integer_value(value_tag::INT, *value),
        Object::Float(value) => float_value(value.into_inner()),
        Object::String(value) => buffered_string(context, value.as_bytes()),
        Object::Char(value) => integer_value(value_tag::CHAR, *value as u32 as i64),
        _ => encode_handle(context, value.clone())?,
    })
}

fn integer_value(tag: u32, integer: i64) -> AbiValue {
    AbiValue {
        tag,
        integer,
        ..AbiValue::void()
    }
}

fn float_value(float: f64) -> AbiValue {
    AbiValue {
        tag: value_tag::FLOAT,
        float,
        ..AbiValue::void()
    }
}

fn string_value(bytes: &[u8]) -> AbiValue {
    AbiValue {
        tag: value_tag::STRING,
        bytes: bytes.as_ptr(),
        bytes_len: bytes.len(),
        ..AbiValue::void()
    }
}

fn buffered_string(context: &mut PluginCallContext, bytes: &[u8]) -> AbiValue {
    context.string_buffers.push(bytes.to_vec());
    let bytes = context
        .string_buffers
        .last()
        .expect("just inserted plugin string buffer");
    string_value(bytes)
}

fn encode_handle(context: &mut PluginCallContext, value: Object) -> Result<AbiValue, String> {
    let handle = context
        .handles
        .borrow_mut()
        .insert(value)
        .map_err(|error| format!("Native plugin host handle allocation failed: {error}"))?;
    Ok(AbiValue {
        tag: value_tag::HANDLE,
        handle,
        ..AbiValue::void()
    })
}

fn decode_value(context: &mut PluginCallContext, value: AbiValue) -> Result<Object, String> {
    match value.tag {
        value_tag::VOID => Ok(Object::Void),
        value_tag::BOOL => match value.integer {
            0 => Ok(Object::Boolean(false)),
            1 => Ok(Object::Boolean(true)),
            _ => Err("Native plugin returned an invalid Bool value.".to_string()),
        },
        value_tag::INT => Ok(Object::Integer(value.integer)),
        value_tag::FLOAT => Ok(Object::Float(OrderedFloat(value.float))),
        value_tag::STRING => Ok(Object::String(copy_abi_string(AbiSlice {
            data: value.bytes,
            len: value.bytes_len,
        })?)),
        value_tag::CHAR => {
            let codepoint = u32::try_from(value.integer)
                .map_err(|_| "Native plugin returned an invalid Char value.".to_string())?;
            char::from_u32(codepoint)
                .map(Object::Char)
                .ok_or_else(|| "Native plugin returned an invalid Char value.".to_string())
        }
        value_tag::HANDLE => context
            .handles
            .borrow()
            .get(value.handle)
            .cloned()
            .ok_or_else(|| "Native plugin returned an unknown host handle.".to_string()),
        _ => Err(format!(
            "Native plugin returned unsupported value tag {}.",
            value.tag
        )),
    }
}

fn validate_return_type(value: &Object, expected: u32) -> Result<(), String> {
    let valid = match expected {
        plugin_abi::type_tag::VOID => matches!(value, Object::Void),
        plugin_abi::type_tag::BOOL => matches!(value, Object::Boolean(_)),
        plugin_abi::type_tag::INT => matches!(value, Object::Integer(_)),
        plugin_abi::type_tag::FLOAT => matches!(value, Object::Float(_)),
        plugin_abi::type_tag::STRING => matches!(value, Object::String(_)),
        plugin_abi::type_tag::CHAR => matches!(value, Object::Char(_)),
        plugin_abi::type_tag::FOREIGN => matches!(value, Object::Foreign(_)),
        plugin_abi::type_tag::VALUE => true,
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(format!(
            "Native plugin returned a value that does not match ABI type tag {expected}."
        ))
    }
}

fn copy_abi_string(value: AbiSlice) -> Result<String, String> {
    let bytes = unsafe { copy_abi_bytes(value.data, value.len) }?;
    String::from_utf8(bytes).map_err(|_| "Native plugin supplied invalid UTF-8.".to_string())
}

unsafe fn copy_abi_bytes(data: *const u8, len: usize) -> Result<Vec<u8>, String> {
    if len > MAX_ABI_BYTES {
        return Err("Native plugin supplied an oversized byte slice.".to_string());
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    if data.is_null() {
        return Err("Native plugin supplied a null byte-slice pointer.".to_string());
    }
    Ok(unsafe { slice::from_raw_parts(data, len) }.to_vec())
}

unsafe fn copy_abi_values(values: *const AbiValue, len: usize) -> Result<Vec<AbiValue>, String> {
    if len > MAX_ABI_ITEMS {
        return Err("Native plugin supplied too many ABI values.".to_string());
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    if values.is_null() {
        return Err("Native plugin supplied a null ABI-value pointer.".to_string());
    }
    Ok(unsafe { slice::from_raw_parts(values, len) }.to_vec())
}

unsafe fn copy_type_tags(values: *const u32, len: usize) -> Result<Vec<u32>, String> {
    if len > MAX_PARAMETERS {
        return Err(format!(
            "Native plugin function exceeds the {MAX_PARAMETERS}-parameter limit."
        ));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    if values.is_null() {
        return Err("Native plugin supplied a null parameter-type pointer.".to_string());
    }
    Ok(unsafe { slice::from_raw_parts(values, len) }.to_vec())
}

fn host_context<'a>(context: *mut c_void) -> Result<&'a mut HostContext, String> {
    if context.is_null() {
        return Err("Native plugin supplied a null host context.".to_string());
    }
    Ok(unsafe { &mut *(context as *mut HostContext) })
}

fn record_error(context: *mut c_void, message: String) {
    let Ok(context) = host_context(context) else {
        return;
    };
    match context.phase {
        HostPhase::Register(registration) if !registration.is_null() => {
            unsafe { &mut *registration }.error = Some(message);
        }
        HostPhase::Call(call) if !call.is_null() => unsafe { &mut *call }.error = Some(message),
        _ => (),
    }
}

fn ffi_status(
    context: *mut c_void,
    operation: impl FnOnce(&mut HostContext) -> Result<(), String>,
) -> i32 {
    match catch_unwind(AssertUnwindSafe(|| {
        let context = host_context(context)?;
        operation(context)
    })) {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => {
            record_error(context, error);
            -1
        }
        Err(_) => {
            record_error(context, "Host API operation panicked.".to_string());
            -1
        }
    }
}

unsafe extern "C-unwind" fn host_register_function(
    context: *mut c_void,
    name: AbiSlice,
    parameter_types: *const u32,
    parameter_count: usize,
    return_type: u32,
    function: Option<PluginFunction>,
    user_data: *mut c_void,
) -> i32 {
    ffi_status(context, |context| {
        let HostPhase::Register(registration_ptr) = context.phase else {
            return Err("register_function is only valid during plugin registration.".to_string());
        };
        let registration = unsafe { &mut *registration_ptr };
        let name = copy_abi_string(name)?;
        if name.trim().is_empty() || name.contains('.') {
            return Err(
                "Native plugin function names must be non-empty and contain no dots.".into(),
            );
        }
        if registration
            .registered_functions
            .iter()
            .any(|registered| registered.eq_ignore_ascii_case(&name))
        {
            return Err(format!(
                "Native plugin function '{name}' is already registered."
            ));
        }
        let function =
            function.ok_or_else(|| "Native plugin registered a null function.".to_string())?;
        let parameter_tags = unsafe { copy_type_tags(parameter_types, parameter_count) }?;
        let parameters = parameter_tags
            .iter()
            .map(|tag| type_datatype(*tag))
            .collect::<Result<Vec<_>, _>>()?;
        let result = type_datatype(return_type)?;
        let binding = PluginFunctionBinding {
            library: Rc::clone(&context.library),
            handles: Rc::clone(&registration.handles),
            function,
            user_data,
            parameter_types: parameter_tags,
            return_type,
        };
        registration.module.raw_func_structured(
            &name,
            parameters,
            result,
            move |interpreter, arguments| {
                invoke_plugin_function(interpreter, &binding, arguments)
            },
        );
        registration.registered_functions.insert(name);
        Ok(())
    })
}

unsafe extern "C-unwind" fn host_call_value(
    context: *mut c_void,
    callable_handle: u64,
    arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    ffi_status(context, |context| {
        if result.is_null() {
            return Err("call_value received a null result pointer.".to_string());
        }
        let HostPhase::Call(call_ptr) = context.phase else {
            return Err("call_value is only valid while a plugin function is running.".into());
        };
        let call = unsafe { &mut *call_ptr };
        let callable = {
            let handles = call.handles.borrow();
            let Some(Object::Callable(callable)) = handles.get(callable_handle) else {
                return Err("call_value handle does not refer to a callable.".to_string());
            };
            callable.clone()
        };
        let abi_arguments = unsafe { copy_abi_values(arguments, argument_count) }?;
        let decoded_arguments = abi_arguments
            .into_iter()
            .map(|argument| decode_value(call, argument))
            .collect::<Result<Vec<_>, _>>()?;
        let value = match callable
            .func
            .call(unsafe { &mut *call.interpreter }, decoded_arguments)
        {
            Ok(value) => value,
            Err(ExecOutcome::Diagnostic(error)) => {
                let message = error.to_string();
                call.diagnostic = Some(error);
                return Err(message);
            }
            Err(ExecOutcome::ControlFlow(_)) => {
                return Err("Control-flow signals cannot cross the native plugin ABI.".to_string());
            }
        };
        *unsafe { &mut *result } = encode_any(call, &value)?;
        Ok(())
    })
}

unsafe extern "C-unwind" fn host_make_foreign(
    context: *mut c_void,
    value: *mut c_void,
    drop: Option<plugin_abi::PluginDrop>,
    handle: *mut u64,
) -> i32 {
    ffi_status(context, |context| {
        if value.is_null() {
            return Err("make_foreign received a null value pointer.".to_string());
        }
        if handle.is_null() {
            return Err("make_foreign received a null output pointer.".to_string());
        }
        let HostPhase::Call(call_ptr) = context.phase else {
            return Err("make_foreign is only valid while a plugin function is running.".into());
        };
        let call = unsafe { &mut *call_ptr };
        let foreign = ForeignValue::new(PluginForeignHandle {
            value,
            drop,
            _library: Rc::clone(&context.library),
        });
        let id = call
            .handles
            .borrow_mut()
            .insert(Object::Foreign(foreign))?;
        unsafe { *handle = id };
        Ok(())
    })
}

unsafe extern "C-unwind" fn host_foreign_pointer(
    context: *mut c_void,
    handle: u64,
    value: *mut *mut c_void,
) -> i32 {
    ffi_status(context, |context| {
        if value.is_null() {
            return Err("foreign_pointer received a null output pointer.".to_string());
        }
        let HostPhase::Call(call_ptr) = context.phase else {
            return Err("foreign_pointer is only valid while a plugin function is running.".into());
        };
        let call = unsafe { &mut *call_ptr };
        let foreign = {
            let handles = call.handles.borrow();
            match handles.get(handle) {
                Some(Object::Foreign(foreign)) => foreign.clone(),
                Some(_) => {
                    return Err("foreign_pointer handle does not refer to a foreign value.".to_string());
                }
                None => {
                    return Err("foreign_pointer received an unknown host handle.".to_string());
                }
            }
        };
        let handle = foreign
            .downcast_ref::<PluginForeignHandle>()
            .ok_or_else(|| "Foreign value was not created by this ABI.".to_string())?;
        if !Rc::ptr_eq(&handle._library, &context.library) {
            return Err("Foreign value belongs to a different native plugin.".to_string());
        }
        unsafe { *value = handle.value };
        Ok(())
    })
}

unsafe extern "C-unwind" fn host_report_error(context: *mut c_void, message: AbiSlice) -> i32 {
    ffi_status(context, |context| {
        let message = copy_abi_string(message)?;
        match context.phase {
            HostPhase::Register(registration) => {
                unsafe { &mut *registration }.error = Some(message)
            }
            HostPhase::Call(call) => {
                let call = unsafe { &mut *call };
                call.error = Some(message);
                call.diagnostic = None;
            }
        }
        Ok(())
    })
}

unsafe extern "C-unwind" fn host_release_handle(context: *mut c_void, handle: u64) -> i32 {
    ffi_status(context, |context| {
        let HostPhase::Call(call_ptr) = context.phase else {
            return Err("release_handle is only valid while a plugin function is running.".into());
        };
        let call = unsafe { &mut *call_ptr };
        call.handles.borrow_mut().release(handle)
    })
}

unsafe extern "C-unwind" fn host_intern(
    context: *mut c_void,
    text: AbiSlice,
    symbol: *mut u32,
) -> i32 {
    ffi_status(context, |context| {
        if symbol.is_null() {
            return Err("intern received a null output pointer.".to_string());
        }
        let text = copy_abi_string(text)?;
        let symbol_id = context.interner.borrow_mut().intern(&text).index();
        unsafe { *symbol = symbol_id };
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_incompatible_plugin_abi_versions() {
        let descriptor = PluginDescriptor {
            abi_version: plugin_abi::ABI_VERSION + 1,
            struct_size: std::mem::size_of::<PluginDescriptor>() as u32,
            name: AbiSlice {
                data: std::ptr::null(),
                len: 0,
            },
            register: None,
        };

        assert!(
            validate_descriptor(&descriptor)
                .unwrap_err()
                .contains("Unsupported native plugin ABI version")
        );
    }

    #[test]
    fn accepts_v1_descriptor_at_base_size_and_rejects_truncated_records() {
        let mut descriptor = PluginDescriptor {
            abi_version: plugin_abi::ABI_VERSION,
            struct_size: plugin_abi::PLUGIN_DESCRIPTOR_V1_SIZE as u32,
            name: AbiSlice {
                data: std::ptr::null(),
                len: 0,
            },
            register: None,
        };
        assert!(validate_descriptor(&descriptor).is_ok());
        assert!(descriptor.has_v1_layout());

        descriptor.struct_size = (plugin_abi::PLUGIN_DESCRIPTOR_V1_SIZE - 1) as u32;
        assert!(
            validate_descriptor(&descriptor)
                .unwrap_err()
                .contains("smaller than the v1 descriptor")
        );
        assert!(!descriptor.has_v1_layout());
    }

    #[test]
    fn host_api_exposes_full_v1_layout_and_additive_fields() {
        assert!(HOST_API.has_v1_layout());
        assert!(HOST_API.struct_size as usize >= plugin_abi::HOST_API_V1_SIZE);
        assert!(
            HOST_API.has_field_at(
                std::mem::offset_of!(HostApi, release_handle),
                std::mem::size_of::<Option<plugin_abi::ReleaseHandle>>(),
            )
        );
    }
}
