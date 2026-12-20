use super::*;
use crate::token::Object;

#[test]
fn defines_and_reads_values() {
    let env = Env::new(None);
    env.define("answer", Object::Integer(42));

    assert_eq!(env.get("answer"), Some(Object::Integer(42)));
    assert_eq!(env.get("missing"), None);
}

#[test]
fn lookup_falls_back_to_enclosing_environment() {
    let outer = Env::new(None);
    outer.define("outer", Object::Integer(1));
    let inner = Env::new(Some(outer));

    assert_eq!(inner.get("outer"), Some(Object::Integer(1)));
}

#[test]
fn assign_updates_nearest_value() {
    let outer = Env::new(None);
    outer.define("value", Object::Integer(1));
    let inner = Env::new(Some(outer.clone()));
    inner.define("value", Object::Integer(2));

    assert_eq!(inner.assign("value", Object::Integer(3)), Ok(()));
    assert_eq!(inner.get("value"), Some(Object::Integer(3)));
    assert_eq!(outer.get("value"), Some(Object::Integer(1)));
}

#[test]
fn constants_cannot_be_reassigned() {
    let env = Env::new(None);
    env.define_const("fixed", Object::Integer(10));

    assert_eq!(
        env.assign("fixed", Object::Integer(20)),
        Err(AssignError::Constant)
    );
    assert_eq!(env.get("fixed"), Some(Object::Integer(10)));
}

#[test]
fn assign_at_respects_constant_flag() {
    let outer = Env::new(None);
    outer.define_const("fixed", Object::Integer(10));
    let inner = Env::new(Some(outer));

    assert_eq!(
        inner.assign_at(1, "fixed", Object::Integer(20)),
        Err(AssignError::Constant)
    );
}
