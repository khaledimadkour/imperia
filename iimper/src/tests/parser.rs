use super::*;
use crate::diagnostics::Diagnostics;
use crate::lexer::Lexer;

fn parse_source(source: &str) -> (Result<Vec<Statement>, ParseError>, bool) {
    let mut diagnostics = Diagnostics::default();
    let lexer = Lexer::new(source, "<test>");
    let tokens = lexer.scan_tokens(&mut diagnostics);
    if !diagnostics.is_empty() {
        return (Err(ParseError::new(None, "Lexer error.")), true);
    }

    let mut parser = Parser::new(tokens);
    let result = parser.parse(&mut diagnostics, false);
    (result, !diagnostics.is_empty())
}

fn unwrap_parse(source: &str) -> Vec<Statement> {
    let (result, had_error) = parse_source(source);
    assert!(!had_error, "unexpected parser or lexer error for: {source}");
    result.expect("source should parse successfully")
}

fn function_body(statements: &[Statement]) -> &Block {
    let Statement::Function(function) = &statements[1] else {
        panic!("expected function declaration")
    };
    let Statement::Block(body) = function.body.as_ref() else {
        panic!("expected function body block")
    };
    body
}

#[test]
fn parses_program_declaration_and_typed_let() {
    let statements = unwrap_parse("Program demo; Func main() { Let x: Int = 42; }");

    assert_eq!(statements.len(), 2);
    match &statements[0] {
        Statement::Program(name) => assert_eq!(name.lexeme(), "demo"),
        other => panic!("expected Program, got {other:?}"),
    }
    match &function_body(&statements).statements[0] {
        Statement::Let(declaration) => {
            assert_eq!(declaration.name.lexeme(), "x");
            assert!(matches!(
                declaration.datatype,
                Some(DataType::Primitive(_, _))
            ));
            assert!(matches!(
                declaration.initializer.as_deref(),
                Some(Expression::Literal(LiteralExpr {
                    value: Some(crate::token::Object::Integer(42)),
                }))
            ));
        }
        other => panic!("expected Let, got {other:?}"),
    }
}

#[test]
fn parses_additive_expression_with_multiplication_precedence() {
    let statements = unwrap_parse("Program demo; Func main() { Let value = 1 + 2 * 3; }");
    let Statement::Let(declaration) = &function_body(&statements).statements[0] else {
        panic!("expected Let statement")
    };

    match declaration.initializer.as_deref().unwrap() {
        Expression::Binary(BinaryExpr {
            operator, right, ..
        }) => {
            assert_eq!(operator.token_type(), TokenType::Plus);
            assert!(
                matches!(right.as_ref(), Expression::Binary(BinaryExpr { operator, .. })
                if operator.token_type() == TokenType::Star)
            );
        }
        other => panic!("expected binary expression, got {other:?}"),
    }
}

#[test]
fn parses_assignment_statement_and_operator() {
    let statements = unwrap_parse("Program demo; Func main() { total += 5; }");

    match &function_body(&statements).statements[0] {
        Statement::Assign(assign) => {
            assert_eq!(assign.operator.token_type(), TokenType::PlusEqual);
            assert!(
                matches!(assign.target.as_ref(), Expression::Variable(VariableExpr { name, .. })
                if name.lexeme() == "total")
            );
        }
        other => panic!("expected assignment, got {other:?}"),
    }
}

#[test]
fn parses_function_parameters_and_trailing_expression() {
    let statements =
        unwrap_parse("Program demo; Func add(a: Int, b: Int): Int { Let sum: Int = a + b; sum }");

    match &statements[1] {
        Statement::Function(function) => {
            assert_eq!(function.name.lexeme(), "add");
            assert_eq!(function.params.len(), 2);
            assert!(matches!(
                function.return_type,
                Some(DataType::Primitive(_, _))
            ));
            match function.body.as_ref() {
                Statement::Block(block) => {
                    assert_eq!(block.statements.len(), 1);
                    assert!(matches!(
                        block.trailing_expr.as_deref(),
                        Some(Expression::Variable(_))
                    ));
                }
                other => panic!("expected function block, got {other:?}"),
            }
        }
        other => panic!("expected function, got {other:?}"),
    }
}

#[test]
fn parses_if_else_and_nested_blocks() {
    let statements = unwrap_parse(
        "Program demo; Func main() { If (True) { Proclaim 1; } Else { Proclaim 2; } }",
    );

    match &function_body(&statements).statements[0] {
        Statement::If(if_statement) => {
            assert!(matches!(
                if_statement.condition.as_ref(),
                Expression::Literal(LiteralExpr {
                    value: Some(crate::token::Object::Boolean(true)),
                })
            ));
            assert!(matches!(
                if_statement.then_branch.as_ref(),
                Statement::Block(_)
            ));
            assert!(matches!(
                if_statement.else_branch.as_deref(),
                Some(Statement::Block(_))
            ));
        }
        other => panic!("expected if statement, got {other:?}"),
    }
}

#[test]
fn parses_calls_arrays_and_indexing() {
    let statements = unwrap_parse("Program demo; Func main() { foo([1, 2])[0]; }");

    match &function_body(&statements).statements[0] {
        Statement::Expr(expression) => match expression.expression.as_ref() {
            Expression::Index(index) => {
                assert!(
                    matches!(index.object.as_ref(), Expression::Call(CallExpr { arguments, .. })
                    if arguments.len() == 1)
                );
                assert!(matches!(
                    index.index.as_ref(),
                    Expression::Literal(LiteralExpr {
                        value: Some(crate::token::Object::Integer(0)),
                    })
                ));
            }
            other => panic!("expected index expression, got {other:?}"),
        },
        other => panic!("expected expression statement, got {other:?}"),
    }
}

#[test]
fn parses_case_with_wildcard_and_otherwise_patterns() {
    let statements = unwrap_parse(
        "Program demo; Func main() { Case (value) { When (_) : { 1 } Otherwise { 2 } } }",
    );

    match &function_body(&statements).statements[0] {
        Statement::Case(case_statement) => {
            assert_eq!(case_statement.arms.len(), 1);
            assert!(matches!(case_statement.arms[0].pattern, Pattern::Wildcard));
            assert!(case_statement.otherwise_branch.is_some());
        }
        other => panic!("expected case statement, got {other:?}"),
    }
}

#[test]
fn parses_lambda_expression() {
    let statements =
        unwrap_parse("Program demo; Func main() { Let double = Func |x: Int|: Int x * 2; }");

    match &function_body(&statements).statements[0] {
        Statement::Let(declaration) => {
            assert!(
                matches!(declaration.initializer.as_deref(), Some(Expression::Lambda(LambdaExpr { params, return_type: Some(_), .. }))
                if params.len() == 1)
            );
        }
        other => panic!("expected let statement, got {other:?}"),
    }
}

#[test]
fn rejects_missing_script_declaration() {
    let (result, had_error) = parse_source("Let x = 1;");
    assert!(result.is_err());
    assert!(had_error);
}

#[test]
fn rejects_missing_semicolon_after_program() {
    let (result, had_error) = parse_source("Program demo");
    assert!(result.is_err());
    assert!(had_error);
}

#[test]
fn parses_else_if_chain() {
    let statements = unwrap_parse(
        "Program demo; Func main() { If (a) { 1 } Else If (b) { 2 } Else { 3 } }",
    );

    let Statement::If(outer) = &function_body(&statements).statements[0] else {
        panic!("expected if statement");
    };
    assert!(matches!(
        outer.condition.as_ref(),
        Expression::Variable(VariableExpr { name, .. }) if name.lexeme() == "a"
    ));
    let Some(Statement::If(inner)) = outer.else_branch.as_deref() else {
        panic!("expected Else If to parse as a nested If statement");
    };
    assert!(matches!(
        inner.condition.as_ref(),
        Expression::Variable(VariableExpr { name, .. }) if name.lexeme() == "b"
    ));
    assert!(matches!(
        inner.else_branch.as_deref(),
        Some(Statement::Block(_))
    ));
}

#[test]
fn parses_cast_precedence_and_chaining() {
    let statements = unwrap_parse(
        "Program demo; Func main() { Let x = 1 + 2 As Float * 3; Let y = -4 As Float As Str; }",
    );
    let body = function_body(&statements);

    let Statement::Let(x) = &body.statements[0] else {
        panic!("expected Let statement");
    };
    let Some(Expression::Binary(BinaryExpr {
        operator,
        right,
        ..
    })) = x.initializer.as_deref()
    else {
        panic!("expected additive binary expression");
    };
    assert_eq!(operator.token_type(), TokenType::Plus);
    let Expression::Binary(BinaryExpr {
        operator,
        left,
        right: inner_right,
    }) = right.as_ref()
    else {
        panic!("expected multiplicative binary expression on the right");
    };
    assert_eq!(operator.token_type(), TokenType::Star);
    assert!(matches!(left.as_ref(), Expression::Cast(_)));
    assert!(matches!(
        inner_right.as_ref(),
        Expression::Literal(LiteralExpr {
            value: Some(crate::token::Object::Integer(3)),
        })
    ));

    let Statement::Let(y) = &body.statements[1] else {
        panic!("expected Let statement");
    };
    let Some(Expression::Cast(outer)) = y.initializer.as_deref() else {
        panic!("expected outer cast");
    };
    let Expression::Cast(inner) = outer.expression.as_ref() else {
        panic!("expected chained inner cast");
    };
    assert!(matches!(inner.expression.as_ref(), Expression::Unary(_)));
}

#[test]
fn parses_cast_in_all_expression_positions() {
    unwrap_parse(
        "Program demo;
         Const limit: Float = 1 As Float;
         Struct Point { x: Float }
         Func consume(value: Float): Float { value }
         Func main(): Void {
             Let typed: Float = 2 As Float;
             Let inferred = 3 As Float;
             Let array = [1 As Float, 2 As Float,];
             Let tuple = (1 As Float, 2 As Float,);
             Let grouped = (3 As Float);
             Let lambda = Func |x: Int,|: Float x As Float;
             Let point = Point { x: 4 As Float, };
             typed = 5 As Float;
             consume(6 As Float,);
             Proclaim (typed < 1.0 ? 1 As Float : 2 As Float);
             Let precedence = 1 + 2 As Float;
         }",
    );
}

#[test]
fn parses_trailing_commas_in_all_lists() {
    unwrap_parse(
        "Program demo;
         Enum Color {
             Red,
             Green(Int,),
             Custom(Int, Str,),
         }
         Struct Boxed<T,> {
             value: T,
         }
         Alias Nested = Boxed<Boxed<Int,>>;
         Trait Root {}
         Trait Child: Root, {}
         Class Base() {}
         Class Derived: Base, () {
             Public Func use<T,>(value: T,): T { value }
         }
         Func id<T,>(value: T,): T { value }
         Func apply(f: Func(Int,): Int, value: Int,): Int { f(value) }
         Func main(): Void {
             Let color = Color.Custom(1, \"x\",);
             Let array = [1, 2,];
             Let tuple = (1, 2,);
             Let single = (1,);
             Let fn1 = Func |a: Int,| a;
             Let fn2 = Func |a: Int, b: Int,| a + b;
             id(1,);
             apply(fn1, 2,);
             Case (color) {
                 When (Color.Green(1,)): { 1 }
                 When ((1, 2,)): { 2 }
                 When ((1,)): { 3 }
                 When (Boxed { value: _, }): { 4 }
                 Otherwise { 0 }
             }
         }",
    );
}

#[test]
fn rejects_double_commas_in_lists() {
    for source in [
        "Program demo; Func main() { f(1,,); }",
        "Program demo; Func main() { Let xs = [1,,]; }",
        "Program demo; Func main() { Let xs = (1,,); }",
    ] {
        let (result, had_error) = parse_source(source);
        assert!(result.is_err(), "expected parse error for: {source}");
        assert!(had_error, "expected diagnostics for: {source}");
    }
}
