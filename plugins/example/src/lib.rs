use iimper::{Imperia, Interpreter, IntoObject, Module, Object};

pub fn module() -> Module {
    let mut module = Module::new("ExamplePlugin");
    module.raw_func(
        "interpreter_access",
        vec![],
        <i64 as IntoObject>::datatype(),
        |interpreter, _| {
            interpreter.add_library_root(std::env::temp_dir());
            Ok(Object::Integer(1))
        },
    );
    module.raw_func(
        "plugin_value",
        vec![],
        <i64 as IntoObject>::datatype(),
        |_, _| Ok(Object::Integer(42)),
    );
    module
}

pub fn register(interpreter: &mut Interpreter) -> Result<(), String> {
    interpreter.register_native_module(module())
}

pub fn register_with_session(session: &mut Imperia) -> Result<(), String> {
    session.register_native_module(module())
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
