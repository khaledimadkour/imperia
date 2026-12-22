use super::*;
use crate::Interner;
use crate::token::Object;

#[test]
fn root_and_child_environments_share_symbol_keys_without_an_interner() {
    let mut interner = Interner::default();
    let symbol = interner.intern("shared");
    let root = Env::new_root();
    root.define_symbol(symbol, Object::Integer(1));
    let child = Env::new(root);

    assert_eq!(child.get_symbol(symbol), Some(Object::Integer(1)));
}

#[test]
fn defines_and_reads_values() {
    let mut interner = Interner::default();
    let answer = interner.intern("answer");
    let missing = interner.intern("missing");
    let env = Env::new_root();
    env.define_symbol(answer, Object::Integer(42));

    assert_eq!(env.get_symbol(answer), Some(Object::Integer(42)));
    assert_eq!(env.get_symbol(missing), None);
}

#[test]
fn lookup_falls_back_to_enclosing_environment() {
    let mut interner = Interner::default();
    let outer_symbol = interner.intern("outer");
    let outer = Env::new_root();
    outer.define_symbol(outer_symbol, Object::Integer(1));
    let inner = Env::new(outer);

    assert_eq!(inner.get_symbol(outer_symbol), Some(Object::Integer(1)));
}

#[test]
fn assign_updates_nearest_value() {
    let mut interner = Interner::default();
    let value = interner.intern("value");
    let outer = Env::new_root();
    outer.define_symbol(value, Object::Integer(1));
    let inner = Env::new(outer.clone());
    inner.define_at(0, value, Object::Integer(2));

    assert_eq!(inner.assign_at(0, 0, value, Object::Integer(3)), Ok(()));
    assert_eq!(inner.get_at(0, 0, value), Some(Object::Integer(3)));
    assert_eq!(outer.get_symbol(value), Some(Object::Integer(1)));
}

#[test]
fn constants_cannot_be_reassigned() {
    let mut interner = Interner::default();
    let fixed = interner.intern("fixed");
    let env = Env::new_root();
    env.define_const_symbol(fixed, Object::Integer(10));

    assert_eq!(
        env.assign_symbol(fixed, Object::Integer(20)),
        Err(AssignError::Constant)
    );
    assert_eq!(env.get_symbol(fixed), Some(Object::Integer(10)));
}

#[test]
fn assign_at_respects_constant_flag() {
    let mut interner = Interner::default();
    let fixed = interner.intern("fixed");
    let outer = Env::new_root();
    outer.define_const_symbol(fixed, Object::Integer(10));
    let inner = Env::new(outer);

    assert_eq!(
        inner.assign_symbol_at(1, fixed, Object::Integer(20)),
        Err(AssignError::Constant)
    );
}

#[test]
fn slot_frames_store_and_guard_locals() {
    let mut interner = Interner::default();
    let name = interner.intern("local");
    let root = Env::new_root();
    let frame = Env::new(root);

    frame.define_at(2, name, Object::Integer(7));
    assert_eq!(frame.get_at(0, 2, name), Some(Object::Integer(7)));
    assert_eq!(frame.get_at(0, 0, name), None);

    frame.define_const_at(1, name, Object::Integer(9));
    assert_eq!(
        frame.assign_at(0, 1, name, Object::Integer(10)),
        Err(AssignError::Constant)
    );
    assert_eq!(frame.assign_at(0, 2, name, Object::Integer(10)), Ok(()));
    assert_eq!(frame.get_at(0, 2, name), Some(Object::Integer(10)));
}
