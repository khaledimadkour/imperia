use std::sync::Arc;

use crate::{
    Imperia,
    token::{Object, SourceFile, Token},
    token_type::{TokenType, get_keyword}
};

/// A Lexer holds the internal state while processing the text to recognise and extract the tokens
pub struct Lexer {
    source:  Vec<char>,
    tokens:  Vec<Token>,
    start:   usize,
    current: usize,
    line:    u32,
    templates: Vec<TemplateContext>,
    source_file: Option<Arc<SourceFile>>,
}

impl Lexer {
    /// Creates a lexer whose tokens remember which file they came from.
    pub fn new(source: Vec<char>, name: &str) -> Self {
        let text: String = source.iter().collect();
        let source_file = Arc::new(SourceFile::new(name, text));
        Lexer { source, tokens: vec![], start: 0, current: 0, line: 1, templates: vec![], source_file: Some(source_file) }
    }

    fn make_token(&self, token_type: TokenType, lexeme: String, literal: Option<Object>, line: u32, column: u32, offset: usize, length: usize) -> Token {
        let token = Token::with_span(token_type, lexeme, literal, line, column, offset, length);
        match &self.source_file {
            Some(source) => token.with_source(source.clone()),
            None => token,
        }
    }

    pub fn scan_tokens(mut self, imperia: &mut Imperia) -> Vec<Token> {

        while !self.is_at_end() {
            self.start = self.current;
            if self.templates.last().is_some_and(|ctx| !ctx.in_interpolation) {
                self.scan_template_text(imperia);
            } else {
                self.scan_token(imperia);
            }
        }

        if !self.templates.is_empty() {
            imperia.error(self.line, self.column_at(self.start), "Unterminated interpolated string");
        }

        self.tokens.push(self.make_token(TokenType::EOF, String::from(""), Option::None, self.line, self.column_at(self.current), self.current, 0));
        self.tokens
    }

    fn scan_token(&mut self, imperia: &mut Imperia) {

        let current_char: char = self.advance();

        match current_char {
            '(' => self.add_token(TokenType::LeftParen,    None),
            ')' => self.add_token(TokenType::RightParen,   None),
            '[' => self.add_token(TokenType::LeftBracket,  None),
            ']' => self.add_token(TokenType::RightBracket, None),
            '{' => {
                if let Some(ctx) = self.templates.last_mut() {
                    if ctx.in_interpolation {
                        ctx.brace_depth += 1;
                    }
                }
                self.add_token(TokenType::LeftBrace, None);
            }
            '}' => {
                let mut closes_interpolation = false;
                if let Some(ctx) = self.templates.last_mut() {
                    if ctx.in_interpolation {
                        if ctx.brace_depth > 0 {
                            ctx.brace_depth -= 1;
                        } else {
                            ctx.in_interpolation = false;
                            closes_interpolation = true;
                        }
                    }
                }
                if closes_interpolation {
                    self.add_token(TokenType::InterpolationEnd, None);
                } else {
                    self.add_token(TokenType::RightBrace, None);
                }
            }
            ',' => self.add_token(TokenType::Comma,        None),
            ';' => self.add_token(TokenType::Semicolon,    None),
            ':' => self.add_token(TokenType::Colon,        None),
            '?' => self.add_token(TokenType::Question,     None),

            '.' => {
                let token_type = if self.next_matches('.') {TokenType::DotDot} else {TokenType::Dot};
                self.add_token(token_type, None);
            },
            '!' => {
                let token_type = if self.next_matches('=') {TokenType::BangEqual} else {TokenType::Bang};
                self.add_token(token_type, None);
            },
            '=' => {
                let token_type = if self.next_matches('=') {TokenType::EqualEqual} else {TokenType::Equal};
                self.add_token(token_type, None);
            },
            '+' => {
                let token_type = if self.next_matches('=') {TokenType::PlusEqual} else {TokenType::Plus};
                self.add_token(token_type, None);
            },
            '-' => {
                let token_type = if self.next_matches('=') {TokenType::MinusEqual} else {TokenType::Minus};
                self.add_token(token_type, None);
            },
            '%' => {
                let token_type = if self.next_matches('=') {TokenType::PercentEqual} else {TokenType::Percent};
                self.add_token(token_type, None);
            },
            '&' => {
                let token_type = if self.next_matches('=') {TokenType::AmpersandEqual} else {TokenType::Ampersand};
                self.add_token(token_type, None);
            },
            '|' => {
                let token_type = if self.next_matches('=') {TokenType::PipeEqual} else {TokenType::Pipe};
                self.add_token(token_type, None);
            },
            '^' => {
                let token_type = if self.next_matches('=') {TokenType::CaretEqual} else {TokenType::Caret};
                self.add_token(token_type, None);
            },

            '>' => {
                let token_type = if self.next_matches('=') {
                    TokenType::GreaterEqual
                } else if self.next_matches('>') {
                    if self.next_matches('=') {
                        TokenType::GreaterGreaterEqual
                    } else {
                        TokenType::GreaterGreater
                    }
                } else {
                    TokenType::Greater
                };
                
                self.add_token(token_type, None);
            },
            '<' => {
                let token_type = if self.next_matches('=') {
                    TokenType::LesserEqual
                } else if self.next_matches('<') {
                    if self.next_matches('=') {
                        TokenType::LesserLesserEqual
                    } else {
                        TokenType::LesserLesser
                    }
                } else {
                    TokenType::Lesser
                };
                
                self.add_token(token_type, None);
            },
            '*' => {
                let token_type = if self.next_matches('=') {
                    TokenType::StarEqual
                } else if self.next_matches('*') {
                    if self.next_matches('=') {
                        TokenType::StarStarEqual
                    } else {
                        TokenType::StarStar
                    }
                } else {
                    TokenType::Star
                };
                
                self.add_token(token_type, None);
            },

            '/' => {
                if self.next_matches('/') { // Comment
                    while self.lookahead() != '\n' && !self.is_at_end() {
                        self.advance();
                    } // Skips until end of line or end of file
                
                } else if self.next_matches('*') {
                    let mut counter = 0;
                    while !self.is_at_end() {
                        if self.lookahead() == '\n' {
                            self.line += 1;
                        }
                        if self.lookahead() == '*' && self.lookahead_next() == '/' {
                            if counter == 0 {break}
                            counter -= 1;
                        } else if self.lookahead() == '/' && self.lookahead_next() == '*' {
                            counter += 1;
                        }
                        self.advance();
                    }

                    if self.is_at_end() {
                        imperia.error(self.line, self.column_at(self.start), "Unterminated block comment");
                        return;
                    }
                    
                    self.advance(); // consumes '*'
                    self.advance(); // consumes '/'

                } else if self.next_matches('=') {
                    self.add_token(TokenType::SlashEqual, None);
                } else {
                    self.add_token(TokenType::Slash, None);
                }
            },

            ' ' | '\r' | '\t' => (), // whitespace
            '\n' => self.line += 1, // newline

            // Literals
            '"' => self.string(imperia),
            '`' => {
                self.add_token(TokenType::TemplateStart, None);
                self.templates.push(TemplateContext { in_interpolation: false, brace_depth: 0 });
            }
            '\'' => self.char(imperia),
            num if num.is_ascii_digit() => {self.number(imperia)},
            
            letter if Self::is_alpha(letter) => {self.identifier()},

            _ => imperia.error(self.line, self.column_at(self.start), "Unexpected character.")
        };
    }

    fn scan_template_text(&mut self, imperia: &mut Imperia) {
        let mut text = String::new();
        loop {
            if self.is_at_end() {
                imperia.error(self.line, self.column_at(self.start), "Unterminated interpolated string");
                self.templates.pop();
                return;
            }
            let c = self.advance();
            if c == '`' {
                self.push_template_text(text);
                self.tokens.push(self.make_token(TokenType::TemplateEnd, "`".to_string(), None, self.line, self.column_at(self.current.saturating_sub(1)), self.current.saturating_sub(1), 1));
                self.templates.pop();
                return;
            }
            if c == '$' && self.lookahead() == '{' {
                self.advance();
                self.push_template_text(text);
                self.tokens.push(self.make_token(TokenType::InterpolationStart, "${".to_string(), None, self.line, self.column_at(self.current.saturating_sub(2)), self.current.saturating_sub(2), 2));
                if let Some(ctx) = self.templates.last_mut() {
                    ctx.in_interpolation = true;
                    ctx.brace_depth = 0;
                }
                return;
            }
            if c == '{' {
                if self.lookahead() == '{' {
                    self.advance();
                    text.push('{');
                    continue;
                }
                imperia.error(self.line, self.column_at(self.start), "Unexpected '{' in interpolated string");
                self.templates.pop();
                return;
            }
            if c == '}' {
                if self.lookahead() == '}' {
                    self.advance();
                    text.push('}');
                    continue;
                }
                imperia.error(self.line, self.column_at(self.start), "Unexpected '}' in interpolated string");
                self.templates.pop();
                return;
            }
            if c == '\\' {
                if self.is_at_end() {
                    imperia.error(self.line, self.column_at(self.start), "Unterminated interpolated string");
                    self.templates.pop();
                    return;
                }
                let next = self.advance();
                if next == '\n' {
                    self.line += 1;
                }
                text.push(Self::decode_escape(next));
                continue;
            }
            if c == '\n' {
                self.line += 1;
            }
            text.push(c);
        }
    }

    fn push_template_text(&mut self, text: String) {
        if !text.is_empty() {
            let length = text.chars().count();
            self.tokens.push(self.make_token(
                TokenType::TemplateText,
                text.clone(),
                Some(Object::String(text)),
                self.line,
                self.column_at(self.start),
                self.start,
                length,
            ));
        }
    }

    fn identifier(&mut self) {
        while Self::is_alphanumeric(self.lookahead()) {self.advance();}

        let text: String = self.source[self.start..self.current].iter().collect();
        let token_type = get_keyword(&text).unwrap_or(TokenType::Identifier);

        self.add_token(token_type, None);
    }

    fn number(&mut self, imperia: &mut Imperia) {
        while self.lookahead().is_ascii_digit() { self.advance(); }

        if self.lookahead() == '.' && self.lookahead_next().is_ascii_digit() {
            self.advance();

            while self.lookahead().is_ascii_digit() {
                self.advance();
            }

            let number = match self.source[self.start..self.current].into_iter().collect::<String>().parse() {
                Ok(num) => num,
                _ => {
                    imperia.error(self.line, self.column_at(self.start), "Float Overflow");
                    return;
                }
            };
            self.add_token(TokenType::Float, Some(Object::Float(number)));
        } else {
            let number = match self.source[self.start..self.current].into_iter().collect::<String>().parse() {
                Ok(num) => num,
                _ => {
                    imperia.error(self.line, self.column_at(self.start), "Integer Overflow");
                    return;
                }
            };
            self.add_token(TokenType::Integer, Some(Object::Integer(number)));
        }
    }

    fn is_alpha(char: char) -> bool {
        char.is_alphabetic() || char == '_'
    }

    fn is_alphanumeric(char: char) -> bool {
        Self::is_alpha(char) || char.is_ascii_digit()
    }

    fn decode_escape(c: char) -> char {
        match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            '0' => '\0',
            '\\' => '\\',
            '"' => '"',
            '\'' => '\'',
            '`' => '`',
            '$' => '$',
            other => other,
        }
    }

    fn string(&mut self, imperia: &mut Imperia) {
        let mut value = String::new();
        while !self.is_at_end() {
            let c = self.advance();
            if c == '"' {
                self.tokens.push(self.make_token(
                    TokenType::String,
                    value.clone(),
                    Some(Object::String(value)),
                    self.line,
                    self.column_at(self.start),
                    self.start,
                    self.current - self.start,
                ));
                return;
            }
            if c == '\\' {
                if self.is_at_end() {
                    break;
                }
                let escaped = self.advance();
                if escaped == '\n' {
                    self.line += 1;
                }
                value.push(Self::decode_escape(escaped));
            } else {
                if c == '\n' {
                    self.line += 1;
                }
                value.push(c);
            }
        }
        imperia.error(self.line, self.column_at(self.start), "Unterminated string");
    }

    fn char(&mut self, imperia: &mut Imperia) {
        if self.is_at_end() {
            imperia.error(self.line, self.column_at(self.start), "Unterminated character");
            return;
        }
        let c = self.advance();
        let value = if c == '\\' {
            if self.is_at_end() {
                imperia.error(self.line, self.column_at(self.start), "Unterminated character");
                return;
            }
            Self::decode_escape(self.advance())
        } else {
            c
        };
        if self.is_at_end() || self.advance() != '\'' {
            imperia.error(self.line, self.column_at(self.start), "Unterminated or invalid character literal");
            return;
        }
        self.add_token(TokenType::Char, Some(Object::Char(value)));
    }

    fn column_at(&self, index: usize) -> u32 {
        let mut column = 1u32;
        let mut position = index.min(self.source.len());
        while position > 0 {
            position -= 1;
            if self.source[position] == '\n' {
                break;
            }
            column += 1;
        }
        column
    }

    fn lookahead(&self) -> char {
        if self.is_at_end() {return '\0'}
        self.source[self.current]
    }

    fn lookahead_next(&self) -> char {
        if self.current+1 >= self.source.len() {return '\0'}
        self.source[self.current+1]
    }

    fn next_matches(&mut self, expected: char) -> bool {
        if self.is_at_end() {return false}
        if self.source[self.current] != expected {
            return false
        }

        self.current += 1;
        true
    }


    fn advance(&mut self) -> char {
        let c = self.source[self.current];
        self.current += 1;
        c
    }

    fn add_token(&mut self, token_type: TokenType, literal: Option<Object>) {
        let text: String = self.source[self.start..self.current].iter().collect();
        let column = self.column_at(self.start);
        self.tokens.push(self.make_token(token_type, text, literal, self.line, column, self.start, self.current - self.start));
    }
    fn is_at_end(&self) -> bool {
        self.current >= self.source.len()
    }
}

struct TemplateContext {
    in_interpolation: bool,
    brace_depth: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token_type::TokenType;

    fn scan(source: &str) -> (Vec<Token>, bool) {
        let mut imperia = Imperia { is_repl: false, had_error: false, had_runtime_error: false, script_dir: None, sources: vec![] };
        let lexer = Lexer::new(source.chars().collect(), "<test>");
        let tokens = lexer.scan_tokens(&mut imperia);
        (tokens, imperia.had_error)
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
        assert_eq!(types_of(&tokens)[0], TokenType::EOF);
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
        assert_eq!(tokens[0].literal().clone(), Some(Object::String("a\nb".to_string())));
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
    fn columns_reset_on_each_line() {
        let (tokens, _) = scan("first\nsecond");
        assert_eq!(tokens[0].line(), 1);
        assert_eq!(tokens[0].column(), 1);
        assert_eq!(tokens[1].line(), 2);
        assert_eq!(tokens[1].column(), 1);
    }
}
