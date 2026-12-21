use super::*;
use crate::diagnostics::Diagnostics;
use crate::token_type::TokenType;

fn scan(source: &str) -> (Vec<Token>, bool) {
    let mut diagnostics = Diagnostics::default();
    let lexer = Lexer::new(source, "<test>");
    let tokens = lexer.scan_tokens(&mut diagnostics);
    (tokens, !diagnostics.is_empty())
}

fn types_of(tokens: &[Token]) -> Vec<TokenType> {
    tokens.iter().map(|t| t.token_type()).collect()
}

#[test]
fn single_char_tokens() {
    let (tokens, had_error) = scan("(){},.;:?");
    assert!(!had_error);
    assert_eq!(tokens.len(), 10);
}

#[test]
fn two_char_operators_prefer_longest_match() {
    let (tokens, _) = scan("!= = += -");
    assert_eq!(types_of(&tokens)[0], TokenType::BangEqual);
}

#[test]
fn three_char_operator_shift_assign() {
    let (tokens, _) = scan(">>=");
    assert_eq!(types_of(&tokens)[0], TokenType::GreaterGreaterEqual);
}

#[test]
fn line_comment_is_skipped() {
    let (tokens, _) = scan("// comment\n42");
    assert_eq!(types_of(&tokens)[0], TokenType::Integer);
}

#[test]
fn nested_block_comment() {
    let (tokens, had_error) = scan("/* outer /* inner */ still outer */ 1");
    assert!(!had_error);
    assert_eq!(types_of(&tokens)[0], TokenType::Integer);
}

#[test]
fn unterminated_block_comment_errors() {
    let (_, had_error) = scan("/* never closes");
    assert!(had_error);
}

#[test]
fn block_comment_advances_line_count() {
    let (tokens, _) = scan("/* line1\nline2\nline3 */ x");
    assert_eq!(tokens[0].line(), 3);
}

#[test]
fn valid_char_literal() {
    let (tokens, had_error) = scan("'a'");
    assert!(!had_error);
    assert_eq!(types_of(&tokens)[0], TokenType::Char);
}

#[test]
fn multi_char_literal_is_rejected() {
    let (_, had_error) = scan("'ab'");
    assert!(had_error);
}

#[test]
fn unterminated_char_literal_errors() {
    let (_, had_error) = scan("'a");
    assert!(had_error);
}

#[test]
fn integer_and_float_literals() {
    let (tokens, _) = scan("42 3.14");
    let ts = types_of(&tokens);
    assert_eq!(ts[0], TokenType::Integer);
    assert_eq!(ts[1], TokenType::Float);
}

#[test]
fn integer_overflow_errors_not_panics() {
    let (_, had_error) = scan("99999999999999999999999999999");
    assert!(had_error);
}

#[test]
fn keyword_vs_identifier() {
    let (tokens, _) = scan("If myVar");
    let ts = types_of(&tokens);
    assert_eq!(ts[0], TokenType::If);
    assert_eq!(ts[1], TokenType::Identifier);
}

#[test]
fn identifiers_share_symbols_across_sources_in_a_session() {
    let interner = crate::interner::Interner::shared();
    let mut diagnostics = Diagnostics::default();
    let first =
        Lexer::with_interner("shared", "<first>", interner.clone()).scan_tokens(&mut diagnostics);
    let second =
        Lexer::with_interner("shared other", "<second>", interner).scan_tokens(&mut diagnostics);

    assert_eq!(first[0].symbol(), second[0].symbol());
    assert_ne!(second[0].symbol(), second[1].symbol());
    assert!(first[0].symbol().is_some());
}

#[test]
fn char_type_keyword_vs_char_literal() {
    let (tokens, _) = scan("Char 'x'");
    let ts = types_of(&tokens);
    assert_eq!(ts[0], TokenType::CharTerm);
    assert_eq!(ts[1], TokenType::Char);
}

#[test]
fn unicode_identifier_and_string_are_safe() {
    let (tokens, had_error) = scan(r#""héllo wörld 日本語""#);
    assert!(!had_error);
    assert_eq!(types_of(&tokens)[0], TokenType::String);
}

#[test]
fn empty_source_yields_only_eof() {
    let (tokens, _) = scan("");
    assert_eq!(tokens.len(), 1);
    assert_eq!(types_of(&tokens)[0], TokenType::Eof);
}

#[test]
fn unexpected_character_errors() {
    let (_, had_error) = scan("@");
    assert!(had_error);
}

#[test]
fn escapes_and_interpolation_tokens() {
    let (tokens, had_error) = scan("\"a\\nb\" `hi ${x} {{y}}`");
    assert!(!had_error);
    let ts = types_of(&tokens);
    assert_eq!(ts[0], TokenType::String);
    assert_eq!(
        tokens[0].literal().clone(),
        Some(Object::String("a\nb".to_string()))
    );
    assert_eq!(ts[1], TokenType::TemplateStart);
    assert_eq!(ts[2], TokenType::TemplateText);
    assert_eq!(ts[3], TokenType::InterpolationStart);
    assert_eq!(ts[4], TokenType::Identifier);
    assert_eq!(ts[5], TokenType::InterpolationEnd);
    assert_eq!(ts[6], TokenType::TemplateText);
    assert_eq!(ts[7], TokenType::TemplateEnd);
}

#[test]
fn unicode_identifier() {
    let (tokens, had_error) = scan("héllo 日本語");
    assert!(!had_error);
    assert_eq!(types_of(&tokens)[0], TokenType::Identifier);
    assert_eq!(types_of(&tokens)[1], TokenType::Identifier);
}

#[test]
fn tokens_carry_source_spans() {
    let (tokens, _) = scan("Let x = 42;");
    assert_eq!(tokens[0].column(), 1);
    assert_eq!(tokens[1].column(), 5);
    assert_eq!(tokens[3].column(), 9);
    assert_eq!(tokens[3].offset(), 8);
    assert_eq!(tokens[3].length(), 2);
}

#[test]
fn unicode_token_spans_use_utf8_byte_offsets() {
    let (tokens, _) = scan("éx = 2;");

    assert_eq!(tokens[0].offset(), 0);
    assert_eq!(tokens[0].length(), 3);
    assert_eq!(tokens[1].offset(), 4);
    assert_eq!(tokens[1].column(), 4);
    assert_eq!(tokens[2].offset(), 6);

    let (template_tokens, _) = scan("`é${x}`");
    assert_eq!(template_tokens[1].offset(), 1);
    assert_eq!(template_tokens[2].column(), 3);
    assert_eq!(template_tokens[1].length(), 2);
    assert_eq!(template_tokens[2].offset(), 3);
}

#[test]
fn columns_reset_on_each_line() {
    let (tokens, _) = scan("first\nsecond");
    assert_eq!(tokens[0].line(), 1);
    assert_eq!(tokens[0].column(), 1);
    assert_eq!(tokens[1].line(), 2);
    assert_eq!(tokens[1].column(), 1);
}
