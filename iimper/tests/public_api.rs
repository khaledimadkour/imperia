use iimper::{Imperia, Interpreter, Module, NativeFunction, Object, Token};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn public_types_are_available_and_native_modules_can_be_registered() {
    let _: Option<Interpreter> = None;
    let _: Option<NativeFunction> = None;
    let _: Option<Object> = None;
    let _: Option<Token> = None;

    let mut imperia = Imperia::new(true);
    let mut module = Module::new("Custom");
    module.func("answer", || 42_i64);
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
        "Program test; Invoke Custom; Func main(): Int { Return Custom.answer(); }",
        "<test>",
    );
    assert!(!imperia.had_error());
    assert!(!imperia.had_runtime_error());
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
