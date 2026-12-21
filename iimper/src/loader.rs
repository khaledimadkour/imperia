pub mod plugin_abi {
    //! Version 1 ABI for trusted, in-process native modules.
    //!
    //! The ABI uses fixed-layout records, byte slices, opaque handles, and
    //! function pointers. Pointers and handles are valid only during the
    //! synchronous callback where they are supplied. Plugins run with host
    //! process privileges and are not sandboxed. Rust plugins should use
    //! `C-unwind` callbacks so the host can catch panics; foreign exceptions
    //! must be caught inside the plugin.
    //!
    //! Export `imperia_plugin_v1` returning a static [`PluginDescriptor`].
    //! Its registration callback adds functions to one root module. A
    //! `Value` parameter accepts any Imperia value; non-scalars cross the ABI
    //! as temporary handles. `Foreign` values are the supported way to keep
    //! plugin-owned resources in Imperia.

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

    /// A scalar value or a callback-scoped opaque host handle.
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
}

use std::{
    collections::HashSet,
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
    error::ExecOutcome,
    interner::SharedInterner,
    interpreter::Interpreter,
    native::Module,
    plugin_abi::{
        AbiSlice, AbiValue, HostApi, PluginDescriptor, PluginEntry, PluginFunction, value_tag,
    },
    token::{ForeignValue, Object, Token},
    token_type::TokenType,
};

const MAX_ABI_BYTES: usize = 16 * 1024 * 1024;
const MAX_ABI_ITEMS: usize = 4096;
const MAX_PARAMETERS: usize = 128;
const ABI_ENTRY_SYMBOL: &[u8] = b"imperia_plugin_v1\0";

pub(crate) type LibraryHandle = Rc<Library>;

pub(crate) struct LoadedPlugin {
    pub(crate) module: Module,
    pub(crate) library: LibraryHandle,
}

struct RegistrationContext {
    module: Module,
    registered_functions: HashSet<String>,
    error: Option<String>,
}

struct PluginCallContext {
    interpreter: *mut Interpreter,
    handles: Vec<Object>,
    string_buffers: Vec<Vec<u8>>,
    error: Option<String>,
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
    if (descriptor.struct_size as usize) < std::mem::size_of::<PluginDescriptor>() {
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

fn invoke_plugin_function(
    interpreter: &mut Interpreter,
    library: LibraryHandle,
    function: PluginFunction,
    user_data: *mut c_void,
    parameter_types: Vec<u32>,
    return_type: u32,
    arguments: Vec<Object>,
) -> Result<Object, String> {
    if arguments.len() != parameter_types.len() {
        return Err(format!(
            "Native plugin expected {} argument(s), got {}.",
            parameter_types.len(),
            arguments.len()
        ));
    }

    let mut call = PluginCallContext {
        interpreter,
        handles: Vec::new(),
        string_buffers: Vec::new(),
        error: None,
    };
    let abi_arguments = arguments
        .iter()
        .zip(&parameter_types)
        .map(|(value, expected)| encode_argument(&mut call, value, *expected))
        .collect::<Result<Vec<_>, _>>()?;
    let mut host_context = HostContext {
        phase: HostPhase::Call(&mut call),
        interner: interpreter.interner(),
        library,
    };
    let mut result = AbiValue::void();
    let status = catch_unwind(AssertUnwindSafe(|| unsafe {
        function(
            user_data,
            &HOST_API,
            &mut host_context as *mut HostContext as *mut c_void,
            abi_arguments.as_ptr(),
            abi_arguments.len(),
            &mut result,
        )
    }))
    .map_err(|_| "Native plugin function panicked.".to_string())?;

    if status != 0 {
        return Err(call
            .error
            .unwrap_or_else(|| format!("Native plugin function failed with status {status}.")));
    }
    if let Some(error) = call.error {
        return Err(error);
    }

    let value = decode_value(&mut call, result)?;
    validate_return_type(&value, return_type)?;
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
    if context.handles.len() >= MAX_ABI_ITEMS {
        return Err("Native plugin call exceeded the host-handle limit.".to_string());
    }
    context.handles.push(value);
    let handle = u64::try_from(context.handles.len())
        .map_err(|_| "Native plugin handle table overflowed.".to_string())?;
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
            .get(
                usize::try_from(value.handle)
                    .ok()
                    .and_then(|handle| handle.checked_sub(1))
                    .ok_or_else(|| "Native plugin returned an invalid host handle.".to_string())?,
            )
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
        let callback_library = Rc::clone(&context.library);
        let callback_parameter_tags = parameter_tags.clone();
        registration
            .module
            .raw_func(&name, parameters, result, move |interpreter, arguments| {
                invoke_plugin_function(
                    interpreter,
                    Rc::clone(&callback_library),
                    function,
                    user_data,
                    callback_parameter_tags.clone(),
                    return_type,
                    arguments,
                )
            });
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
        let index = usize::try_from(callable_handle)
            .ok()
            .and_then(|handle| handle.checked_sub(1))
            .ok_or_else(|| "call_value received an invalid host handle.".to_string())?;
        let Some(Object::Callable(callable)) = call.handles.get(index).cloned() else {
            return Err("call_value handle does not refer to a callable.".to_string());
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
            Err(ExecOutcome::Diagnostic(error)) => return Err(error.to_string()),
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
        if call.handles.len() >= MAX_ABI_ITEMS {
            return Err("Native plugin call exceeded the host-handle limit.".to_string());
        }
        let foreign = ForeignValue::new(PluginForeignHandle {
            value,
            drop,
            _library: Rc::clone(&context.library),
        });
        call.handles.push(Object::Foreign(foreign));
        let id = u64::try_from(call.handles.len())
            .map_err(|_| "Native plugin handle table overflowed.".to_string())?;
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
        let index = usize::try_from(handle)
            .ok()
            .and_then(|handle| handle.checked_sub(1))
            .ok_or_else(|| "foreign_pointer received an invalid host handle.".to_string())?;
        let Some(Object::Foreign(foreign)) = call.handles.get(index) else {
            return Err("foreign_pointer handle does not refer to a foreign value.".to_string());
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
            HostPhase::Call(call) => unsafe { &mut *call }.error = Some(message),
        }
        Ok(())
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
}
