use iimper::{
    BoundMethod, Class, Diagnostic, ExecOutcome, ForeignValue, Function, Imperia, Instance,
    Interner, Interpreter, IntoObject, Module, ModuleId, ModuleLoader, NativeFunction, Token,
    Value,
};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn public_types_are_available_and_native_modules_can_be_registered() {
    let _: Option<Interpreter> = None;
    let _: Option<NativeFunction> = None;
    let _: Option<Value> = None;
    let _: Option<Token> = None;
    let _: Option<ExecOutcome> = None;
    let _: Option<Diagnostic> = None;
    let _: Option<BoundMethod> = None;
    let _: Option<Function> = None;
    let _: Option<Class> = None;
    let _: Option<Instance> = None;
    let _: Option<ModuleId> = None;
    let _: Option<ModuleLoader> = None;

    let mut imperia = Imperia::new(true);
    let mut module = Module::new("Custom");
    module.func("answer", || 42_i64);
    let callback_calls = Arc::new(AtomicUsize::new(0));
    let raw_calls = Arc::clone(&callback_calls);
    module.raw_func(
        "hook",
        vec![],
        <i64 as IntoObject>::datatype(),
        move |interpreter, _| {
            interpreter.add_library_root(std::env::temp_dir());
            raw_calls.fetch_add(1, Ordering::SeqCst);
            Ok(Value::Integer(0))
        },
    );
    imperia.register_native_module(module).unwrap();
    assert!(
        imperia
            .register_native_module(Module::new("Custom"))
            .is_err()
    );
    assert!(
        imperia
            .register_native_module(Module::new("custom"))
            .is_err()
    );

    imperia.run(
        "Program test; Invoke Custom; Func main(): Int { Custom.hook(); Return Custom.answer(); }",
        "<test>",
    );
    assert!(!imperia.had_error());
    assert!(!imperia.had_runtime_error());
    assert_eq!(callback_calls.load(Ordering::SeqCst), 1);

    let handle = ForeignValue::new(42_i64);
    assert_eq!(handle.downcast_ref::<i64>(), Some(&42));
}

#[test]
fn interpreter_state_is_preserved_between_runs() {
    let mut imperia = Imperia::new(true);
    let calls = Arc::new(AtomicUsize::new(0));
    let callback_calls = Arc::clone(&calls);
    let mut module = Module::new("Custom");
    module.func("record", move || {
        callback_calls.fetch_add(1, Ordering::SeqCst);
        1_i64
    });
    imperia.register_native_module(module).unwrap();

    imperia.run(
        "Program first; Invoke Custom; Func main(): Int { Return Custom.record(); }",
        "<first>",
    );
    imperia.run(
        "Program second; Invoke Custom; Func main(): Int { Return Custom.record(); }",
        "<second>",
    );

    assert!(!imperia.had_error());
    assert!(!imperia.had_runtime_error());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn repl_resolver_state_is_preserved_between_runs() {
    let mut imperia = Imperia::new(true);
    imperia.run("Let count: Int = 42;", "<first>");
    assert!(!imperia.had_error());

    imperia.run("count;", "<second>");
    assert!(!imperia.had_error());
    assert!(!imperia.had_runtime_error());
}

#[test]
fn diagnostics_can_be_collected_and_symbols_can_be_resolved() {
    let interner = Interner::shared();
    let symbol = interner.borrow_mut().intern("example");
    assert_eq!(interner.borrow().resolve(symbol), "example");

    let mut imperia = Imperia::new(true);
    imperia.run("missing_name;", "<diagnostic>");
    let diagnostics = imperia.take_diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].kind, iimper::DiagnosticKind::Compile);
    assert!(diagnostics[0].message.contains("missing_name"));
    assert!(diagnostics[0].source.is_some());
    assert!(imperia.take_diagnostics().is_empty());
}

#[test]
fn session_remains_usable_after_native_callback_panics() {
    let mut imperia = Imperia::new(true);
    let mut module = Module::new("Panicking");
    module.raw_func(
        "explode",
        vec![],
        <i64 as IntoObject>::datatype(),
        |_, _| panic!("intentional test panic"),
    );
    imperia.register_native_module(module).unwrap();

    let result = catch_unwind(AssertUnwindSafe(|| {
        imperia.run(
            "Program first; Invoke Panicking; Func main(): Int { Return Panicking.explode(); }",
            "<panic>",
        );
    }));
    assert!(result.is_err());

    imperia.run("42;", "<after-panic>");
    assert!(!imperia.had_error());
    assert!(!imperia.had_runtime_error());
}
