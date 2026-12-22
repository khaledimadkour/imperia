use super::*;
use crate::{
    datatype::{DataType, PrimitiveDataType},
    expression::{BinaryExpr, LiteralExpr, LogicalExpr, UnaryExpr, VariableExpr},
    statement::{Assign, Block, Let},
};
use ordered_float::OrderedFloat;
use std::{cell::Cell, rc::Rc};

fn token(token_type: TokenType, lexeme: &str) -> Token {
    Token::new(token_type, lexeme.to_string(), None, 1)
}

fn identifier(interpreter: &Interpreter, name: &str) -> Token {
    let symbol = interpreter.interner.borrow_mut().intern(name);
    token(TokenType::Identifier, name).with_symbol(symbol)
}

fn literal(value: Object) -> Rc<Expression> {
    Rc::new(Expression::Literal(LiteralExpr { value: Some(value) }))
}

fn variable(interpreter: &Interpreter, name: &str) -> VariableExpr {
    VariableExpr::from_token(identifier(interpreter, name))
}

#[test]
fn variable_expression_carries_resolution_slot() {
    let interpreter = Interpreter::new(false);
    let expression = Rc::new(Expression::Variable(variable(&interpreter, "value")));
    if let Expression::Variable(variable) = expression.as_ref() {
        variable.slot.set(Some(2));
        assert_eq!(variable.slot.get(), Some(2));
    } else {
        unreachable!();
    }
}

#[test]
fn evaluates_integer_arithmetic() {
    let mut interpreter = Interpreter::new(false);
    let expression = Rc::new(Expression::Binary(BinaryExpr {
        left: literal(Object::Integer(2)),
        operator: token(TokenType::Star, "*"),
        right: literal(Object::Integer(3)),
    }));

    assert_eq!(
        interpreter.evaluate(&expression).unwrap(),
        Object::Integer(6)
    );
}

#[test]
fn evaluates_unary_minus_and_bang() {
    let mut interpreter = Interpreter::new(false);
    let minus = Rc::new(Expression::Unary(UnaryExpr {
        operator: token(TokenType::Minus, "-"),
        right: literal(Object::Integer(7)),
    }));
    let bang = Rc::new(Expression::Unary(UnaryExpr {
        operator: token(TokenType::Bang, "!"),
        right: literal(Object::Boolean(true)),
    }));

    assert_eq!(interpreter.evaluate(&minus).unwrap(), Object::Integer(-7));
    assert_eq!(interpreter.evaluate(&bang).unwrap(), Object::Boolean(false));
}

#[test]
fn logical_or_short_circuits() {
    let mut interpreter = Interpreter::new(false);
    let expression = Rc::new(Expression::Logical(LogicalExpr {
        left: literal(Object::Boolean(true)),
        operator: token(TokenType::Or, "Or"),
        right: Rc::new(Expression::Variable(variable(&interpreter, "missing"))),
    }));

    assert_eq!(
        interpreter.evaluate(&expression).unwrap(),
        Object::Boolean(true)
    );
}

#[test]
fn let_assignment_and_compound_assignment_update_globals() {
    let mut interpreter = Interpreter::new(false);
    let name = identifier(&interpreter, "total");
    let symbol = name.symbol().unwrap();
    let declaration = statement::Statement::Let(Let {
        name,
        datatype: None,
        initializer: Some(literal(Object::Integer(5))),
        slot: Cell::new(None),
    });

    assert_eq!(interpreter.execute(&declaration).unwrap(), Object::Void);

    let assignment = statement::Statement::Assign(Assign {
        target: Rc::new(Expression::Variable(variable(&interpreter, "total"))),
        operator: token(TokenType::PlusEqual, "+="),
        value: literal(Object::Integer(3)),
    });

    assert_eq!(interpreter.execute(&assignment).unwrap(), Object::Void);
    assert_eq!(
        interpreter.globals.get_symbol(symbol),
        Some(Object::Integer(8))
    );
}

#[test]
fn block_scope_does_not_leak_locals() {
    let mut interpreter = Interpreter::new(false);
    let name = identifier(&interpreter, "local");
    let symbol = name.symbol().unwrap();
    let block = Block {
        statements: vec![statement::Statement::Let(Let {
            name,
            datatype: None,
            initializer: Some(literal(Object::Integer(9))),
            slot: Cell::new(Some(0)),
        })],
        trailing_expr: None,
    };

    assert_eq!(
        interpreter
            .execute(&statement::Statement::Block(block))
            .unwrap(),
        Object::Void
    );
    assert_eq!(interpreter.globals.get_symbol(symbol), None);
}

#[test]
fn truthiness_matches_language_rules() {
    assert!(!Object::Void.is_truthy());
    assert!(!Object::Integer(0).is_truthy());
    assert!(Object::Integer(1).is_truthy());
    assert!(!Object::Boolean(false).is_truthy());
    assert!(Object::Boolean(true).is_truthy());
}

#[test]
fn object_cast_converts_array_elements() {
    let interpreter = Interpreter::new(false);
    let int = DataType::Primitive(token(TokenType::Int, "Int"), PrimitiveDataType::Int);
    let array_of_ints = DataType::Array(token(TokenType::LeftBracket, "["), Box::new(int));
    let value = Object::array(vec![
        Object::Float(OrderedFloat(2.8)),
        Object::Float(OrderedFloat(-1.2)),
    ]);

    let result = Object::cast(
        value,
        &array_of_ints,
        &token(TokenType::As, "As"),
        &interpreter,
    )
    .unwrap();

    assert_eq!(
        result,
        Object::array(vec![Object::Integer(2), Object::Integer(-2)])
    );
}
