use super::*;
use crate::{
    expression::{BinaryExpr, LiteralExpr, LogicalExpr, UnaryExpr, VariableExpr},
    statement::{Assign, Block, Let},
};
use std::rc::Rc;

fn token(token_type: TokenType, lexeme: &str) -> Token {
    Token::new(token_type, lexeme.to_string(), None, 1)
}

fn literal(value: Object) -> Rc<Expression> {
    Rc::new(Expression::Literal(LiteralExpr { value: Some(value) }))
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
        right: Rc::new(Expression::Variable(VariableExpr {
            name: token(TokenType::Identifier, "missing"),
        })),
    }));

    assert_eq!(
        interpreter.evaluate(&expression).unwrap(),
        Object::Boolean(true)
    );
}

#[test]
fn let_assignment_and_compound_assignment_update_globals() {
    let mut interpreter = Interpreter::new(false);
    let declaration = statement::Statement::Let(Let {
        name: token(TokenType::Identifier, "total"),
        datatype: None,
        initializer: Some(literal(Object::Integer(5))),
    });

    assert_eq!(interpreter.execute(&declaration).unwrap(), Object::Void);

    let assignment = statement::Statement::Assign(Assign {
        target: Rc::new(Expression::Variable(VariableExpr {
            name: token(TokenType::Identifier, "total"),
        })),
        operator: token(TokenType::PlusEqual, "+="),
        value: literal(Object::Integer(3)),
    });

    assert_eq!(interpreter.execute(&assignment).unwrap(), Object::Void);
    assert_eq!(interpreter.globals.get("total"), Some(Object::Integer(8)));
}

#[test]
fn block_scope_does_not_leak_locals() {
    let mut interpreter = Interpreter::new(false);
    let block = Block {
        statements: vec![statement::Statement::Let(Let {
            name: token(TokenType::Identifier, "local"),
            datatype: None,
            initializer: Some(literal(Object::Integer(9))),
        })],
        trailing_expr: None,
    };

    assert_eq!(
        interpreter
            .execute(&statement::Statement::Block(block))
            .unwrap(),
        Object::Void
    );
    assert_eq!(interpreter.globals.get("local"), None);
}

#[test]
fn truthiness_matches_language_rules() {
    assert!(!Interpreter::is_truthy(&Object::Void));
    assert!(!Interpreter::is_truthy(&Object::Integer(0)));
    assert!(Interpreter::is_truthy(&Object::Integer(1)));
    assert!(!Interpreter::is_truthy(&Object::Boolean(false)));
    assert!(Interpreter::is_truthy(&Object::Boolean(true)));
}
