use super::*;
use crate::interner::Interner;
use crate::token::Object;

#[test]
fn root_and_child_environments_share_the_explicit_interner() {
    let interner = Interner::shared();
    let root = Env::new_root(interner.clone());
    let symbol = interner.borrow_mut().intern("shared");
    root.define_symbol(symbol, Object::Integer(1));
    let child = Env::new(root);

    assert_eq!(child.get_symbol(symbol), Some(Object::Integer(1)));
}

#[test]
fn defines_and_reads_values() {
    let env = Env::new_root(Interner::shared());
    env.define("answer", Object::Integer(42));

    assert_eq!(env.get("answer"), Some(Object::Integer(42)));
    assert_eq!(env.get("missing"), None);
}

#[test]
fn lookup_falls_back_to_enclosing_environment() {
    let outer = Env::new_root(Interner::shared());
    outer.define("outer", Object::Integer(1));
    let inner = Env::new(outer);

    assert_eq!(inner.get("outer"), Some(Object::Integer(1)));
}

#[test]
fn assign_updates_nearest_value() {
    let outer = Env::new_root(Interner::shared());
    outer.define("value", Object::Integer(1));
    let inner = Env::new(outer.clone());
    inner.define("value", Object::Integer(2));

    assert_eq!(inner.assign("value", Object::Integer(3)), Ok(()));
    assert_eq!(inner.get("value"), Some(Object::Integer(3)));
    assert_eq!(outer.get("value"), Some(Object::Integer(1)));
}

#[test]
fn constants_cannot_be_reassigned() {
    let env = Env::new_root(Interner::shared());
    env.define_const("fixed", Object::Integer(10));

    assert_eq!(
        env.assign("fixed", Object::Integer(20)),
        Err(AssignError::Constant)
    );
    assert_eq!(env.get("fixed"), Some(Object::Integer(10)));
}

#[test]
fn assign_at_respects_constant_flag() {
    let outer = Env::new_root(Interner::shared());
    outer.define_const("fixed", Object::Integer(10));
    let inner = Env::new(outer);

    assert_eq!(
        inner.assign_at(1, "fixed", Object::Integer(20)),
        Err(AssignError::Constant)
    );
}
