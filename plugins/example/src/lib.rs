use iimper::plugin_abi::{self, AbiSlice, AbiValue, HostApi, PluginDescriptor, PluginFunction};
use iimper::{Imperia, Interpreter, IntoObject, Module, Value};
use std::{cell::Cell, ffi::c_void, ptr};

thread_local! {
    static STORED_CALLBACK: Cell<u64> = const { Cell::new(0) };
}

const ABI_PLUGIN_NAME: &[u8] = b"DynamicExample";

const ABI_DESCRIPTOR: PluginDescriptor = PluginDescriptor {
    abi_version: plugin_abi::ABI_VERSION,
    struct_size: std::mem::size_of::<PluginDescriptor>() as u32,
    name: AbiSlice {
        data: ABI_PLUGIN_NAME.as_ptr(),
        len: ABI_PLUGIN_NAME.len(),
    },
    register: Some(register_abi),
};

pub fn module() -> Module {
    let mut module = Module::new("ExamplePlugin");
    module.raw_func(
        "interpreter_access",
        vec![],
        <i64 as IntoObject>::datatype(),
        |interpreter, _| {
            interpreter.add_library_root(std::env::temp_dir());
            Ok(Value::Integer(1))
        },
    );
    module.raw_func(
        "plugin_value",
        vec![],
        <i64 as IntoObject>::datatype(),
        |_, _| Ok(Value::Integer(42)),
    );
    module
}

pub fn register(interpreter: &mut Interpreter) -> Result<(), String> {
    interpreter.register_native_module(module())
}

pub fn register_with_session(session: &mut Imperia) -> Result<(), String> {
    session.register_native_module(module())
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn imperia_plugin_v1() -> *const PluginDescriptor {
    &ABI_DESCRIPTOR
}

unsafe extern "C-unwind" fn register_abi(host: *const HostApi, context: *mut c_void) -> i32 {
    if host.is_null() {
        return -1;
    }
    let host = unsafe { &*host };
    let Some(register) = host.register_function else {
        return -1;
    };

    let registrations: [(&[u8], &[u32], u32, PluginFunction); 9] = [
        (
            b"plugin_value",
            &[],
            plugin_abi::type_tag::INT,
            abi_plugin_value,
        ),
        (
            b"make_handle",
            &[],
            plugin_abi::type_tag::FOREIGN,
            abi_make_handle,
        ),
        (
            b"read_handle",
            &[plugin_abi::type_tag::FOREIGN],
            plugin_abi::type_tag::INT,
            abi_read_handle,
        ),
        (
            b"invoke",
            &[plugin_abi::type_tag::VALUE],
            plugin_abi::type_tag::INT,
            abi_invoke,
        ),
        (
            b"wrong_return",
            &[],
            plugin_abi::type_tag::INT,
            abi_wrong_return,
        ),
        (
            b"report_failure",
            &[],
            plugin_abi::type_tag::VOID,
            abi_report_failure,
        ),
        (
            b"store_callback",
            &[plugin_abi::type_tag::VALUE],
            plugin_abi::type_tag::VOID,
            abi_store_callback,
        ),
        (
            b"invoke_stored",
            &[],
            plugin_abi::type_tag::INT,
            abi_invoke_stored,
        ),
        (
            b"invoke_stored_ignoring_failures",
            &[],
            plugin_abi::type_tag::VOID,
            abi_invoke_stored_ignoring_failures,
        ),
    ];

    for (name, parameters, return_type, function) in registrations {
        let status = unsafe {
            register(
                context,
                AbiSlice {
                    data: name.as_ptr(),
                    len: name.len(),
                },
                parameters.as_ptr(),
                parameters.len(),
                return_type,
                Some(function),
                ptr::null_mut(),
            )
        };
        if status != 0 {
            return status;
        }
    }
    0
}

unsafe extern "C-unwind" fn abi_plugin_value(
    _user_data: *mut c_void,
    _host: *const HostApi,
    _context: *mut c_void,
    _arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 0 || result.is_null() {
        return -1;
    }
    unsafe {
        *result = AbiValue {
            tag: plugin_abi::value_tag::INT,
            integer: 42,
            ..AbiValue::void()
        };
    }
    0
}

unsafe extern "C-unwind" fn abi_make_handle(
    _user_data: *mut c_void,
    host: *const HostApi,
    context: *mut c_void,
    _arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 0 || result.is_null() || host.is_null() {
        return -1;
    }
    let Some(make_foreign) = (unsafe { &*host }).make_foreign else {
        return -1;
    };
    let value = Box::into_raw(Box::new(73_i64)) as *mut c_void;
    let mut handle = 0;
    let status = unsafe { make_foreign(context, value, Some(drop_i64), &mut handle) };
    if status != 0 {
        unsafe { drop(Box::from_raw(value as *mut i64)) };
        return status;
    }
    unsafe {
        *result = AbiValue {
            tag: plugin_abi::value_tag::HANDLE,
            handle,
            ..AbiValue::void()
        };
    }
    0
}

unsafe extern "C-unwind" fn drop_i64(value: *mut c_void) {
    if !value.is_null() {
        unsafe { drop(Box::from_raw(value as *mut i64)) };
    }
}

unsafe extern "C-unwind" fn abi_read_handle(
    _user_data: *mut c_void,
    host: *const HostApi,
    context: *mut c_void,
    arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 1 || arguments.is_null() || result.is_null() || host.is_null() {
        return -1;
    }
    let argument = unsafe { &*arguments };
    if argument.tag != plugin_abi::value_tag::HANDLE {
        return -1;
    }
    let Some(foreign_pointer) = (unsafe { &*host }).foreign_pointer else {
        return -1;
    };
    let mut value = ptr::null_mut();
    let status = unsafe { foreign_pointer(context, argument.handle, &mut value) };
    if status != 0 || value.is_null() {
        return -1;
    }
    let value = unsafe { *(value as *const i64) };
    unsafe {
        *result = AbiValue {
            tag: plugin_abi::value_tag::INT,
            integer: value,
            ..AbiValue::void()
        };
    }
    0
}

unsafe extern "C-unwind" fn abi_invoke(
    _user_data: *mut c_void,
    host: *const HostApi,
    context: *mut c_void,
    arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 1 || arguments.is_null() || result.is_null() || host.is_null() {
        return -1;
    }
    let argument = unsafe { &*arguments };
    if argument.tag != plugin_abi::value_tag::HANDLE {
        return -1;
    }
    let Some(call_value) = (unsafe { &*host }).call_value else {
        return -1;
    };
    unsafe { call_value(context, argument.handle, ptr::null(), 0, result) }
}

unsafe extern "C-unwind" fn abi_wrong_return(
    _user_data: *mut c_void,
    _host: *const HostApi,
    _context: *mut c_void,
    _arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 0 || result.is_null() {
        return -1;
    }
    unsafe {
        *result = AbiValue {
            tag: plugin_abi::value_tag::BOOL,
            integer: 1,
            ..AbiValue::void()
        };
    }
    0
}

unsafe extern "C-unwind" fn abi_store_callback(
    _user_data: *mut c_void,
    _host: *const HostApi,
    _context: *mut c_void,
    arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 1 || arguments.is_null() || result.is_null() {
        return -1;
    }
    let argument = unsafe { &*arguments };
    if argument.tag != plugin_abi::value_tag::HANDLE {
        return -1;
    }
    STORED_CALLBACK.with(|slot| slot.set(argument.handle));
    unsafe { *result = AbiValue::void() };
    0
}

unsafe extern "C-unwind" fn abi_invoke_stored(
    _user_data: *mut c_void,
    host: *const HostApi,
    context: *mut c_void,
    _arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 0 || result.is_null() || host.is_null() {
        return -1;
    }
    let handle = STORED_CALLBACK.with(Cell::get);
    if handle == 0 {
        return -1;
    }
    let Some(call_value) = (unsafe { &*host }).call_value else {
        return -1;
    };
    unsafe { call_value(context, handle, ptr::null(), 0, result) }
}

unsafe extern "C-unwind" fn abi_invoke_stored_ignoring_failures(
    _user_data: *mut c_void,
    host: *const HostApi,
    context: *mut c_void,
    _arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 0 || result.is_null() || host.is_null() {
        return -1;
    }
    let handle = STORED_CALLBACK.with(Cell::get);
    if handle == 0 {
        return -1;
    }
    let Some(call_value) = (unsafe { &*host }).call_value else {
        return -1;
    };
    let mut ignored = AbiValue::void();
    let _ = unsafe { call_value(context, handle, ptr::null(), 0, &mut ignored) };
    unsafe { *result = AbiValue::void() };
    0
}

unsafe extern "C-unwind" fn abi_report_failure(
    _user_data: *mut c_void,
    host: *const HostApi,
    context: *mut c_void,
    _arguments: *const AbiValue,
    argument_count: usize,
    result: *mut AbiValue,
) -> i32 {
    if argument_count != 0 || result.is_null() || host.is_null() {
        return -1;
    }
    let Some(report_error) = (unsafe { &*host }).report_error else {
        return -1;
    };
    let message = b"expected plugin failure";
    let status = unsafe {
        report_error(
            context,
            AbiSlice {
                data: message.as_ptr(),
                len: message.len(),
            },
        )
    };
    unsafe { *result = AbiValue::void() };
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_plugin_registers_and_runs() {
        let mut session = Imperia::new(true);
        register_with_session(&mut session).unwrap();
        session.run(
            "Program plugin; Invoke ExamplePlugin; Func main(): Int { ExamplePlugin.interpreter_access(); Return ExamplePlugin.plugin_value() + 1; }",
            "<plugin>",
        );
        assert!(!session.had_error());
        assert!(!session.had_runtime_error());
    }
}
