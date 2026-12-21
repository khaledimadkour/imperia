use super::*;

#[test]
fn source_file_stores_name_and_text() {
    let source = SourceFile::new("main.impr", "Let x = 1;");

    assert_eq!(source.name, "main.impr");
    assert_eq!(source.text, "Let x = 1;");
}

#[test]
fn token_span_is_preserved() {
    let token = Token::with_span(TokenType::Identifier, "name".to_string(), None, 3, 5, 12, 4);

    assert_eq!(token.lexeme(), "name");
    assert_eq!(token.line(), 3);
    assert_eq!(token.column(), 5);
    assert_eq!(token.offset(), 12);
    assert_eq!(token.length(), 4);
}

#[test]
fn token_length_uses_utf8_bytes() {
    let token = Token::new(TokenType::Identifier, "é".to_string(), None, 1);

    assert_eq!(token.length(), 2);
}

#[test]
fn object_conversions_preserve_values() {
    assert_eq!(Object::from(42_i64), Object::Integer(42));
    assert_eq!(Object::from(true), Object::Boolean(true));
    assert_eq!(
        Object::from("text".to_string()),
        Object::String("text".to_string())
    );
    assert_eq!(Object::from(()), Object::Void);
}
