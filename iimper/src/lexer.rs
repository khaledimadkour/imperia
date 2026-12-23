use std::sync::Arc;

use crate::{
    diagnostics::Diagnostics,
    interner::SharedInterner,
    token::{Object, SourceFile, Token},
    token_type::{TokenType, get_keyword},
};

/// A Lexer holds the internal state while processing the text to recognise and extract the tokens
pub struct Lexer {
    source_file: Arc<SourceFile>,
    tokens: Vec<Token>,
    start: usize,
    current: usize,
    line: u32,
    column: u32,
    start_line: u32,
    start_column: u32,
    templates: Vec<TemplateContext>,
    interner: SharedInterner,
}

impl Lexer {
    /// Creates a lexer whose tokens remember which file they came from.
    #[cfg(test)]
    pub fn new(source: impl Into<String>, name: &str) -> Self {
        Self::with_interner(source, name, crate::interner::Interner::shared())
    }

    pub(crate) fn with_interner(
        source: impl Into<String>,
        name: &str,
        interner: SharedInterner,
    ) -> Self {
        let source_file = Arc::new(SourceFile::new(name, source));
        Lexer {
            source_file,
            tokens: vec![],
            start: 0,
            current: 0,
            line: 1,
            column: 1,
            start_line: 1,
            start_column: 1,
            templates: vec![],
            interner,
        }
    }

    fn make_token(
        &self,
        token_type: TokenType,
        lexeme: String,
        literal: Option<Object>,
        span: TokenSpan,
    ) -> Token {
        let token = Token::with_span(
            token_type,
            lexeme,
            literal,
            span.line,
            span.column,
            span.offset,
            span.length,
        );
        token.with_source(Arc::clone(&self.source_file))
    }

    fn report_error(&self, diagnostics: &mut Diagnostics, line: u32, column: u32, message: &str) {
        diagnostics.error(line, column, message, Some(Arc::clone(&self.source_file)));
    }

    /// Scans the source code and returns a vector of tokens.
    pub fn scan_tokens(mut self, diagnostics: &mut Diagnostics) -> Vec<Token> {
        while !self.is_at_end() {
            self.start = self.current;
            self.start_line = self.line;
            self.start_column = self.column;

            // If we are inside a template, we need to scan the template text until we reach an interpolation or the end of the template.
            if self
                .templates
                .last()
                .is_some_and(|ctx| !ctx.in_interpolation)
            {
                self.scan_template_text(diagnostics);
            } else {
                self.scan_token(diagnostics);
            }
        }

        if !self.templates.is_empty() {
            self.report_error(
                diagnostics,
                self.start_line,
                self.start_column,
                "Unterminated interpolated string",
            );
        }

        self.tokens.push(self.make_token(
            TokenType::Eof,
            String::from(""),
            Option::None,
            TokenSpan {
                line: self.line,
                column: self.column,
                offset: self.current,
                length: 0,
            },
        ));

        self.tokens
    }

    /// Scans a single token from the source code and adds it to the tokens vector.
    fn scan_token(&mut self, diagnostics: &mut Diagnostics) {
        let current_char: char = self.advance();

        match current_char {
            '(' => self.add_token(TokenType::LeftParen, None),
            ')' => self.add_token(TokenType::RightParen, None),
            '[' => self.add_token(TokenType::LeftBracket, None),
            ']' => self.add_token(TokenType::RightBracket, None),
            '{' => {
                if let Some(ctx) = self.templates.last_mut() && ctx.in_interpolation {
                    ctx.brace_depth += 1;
                }
                self.add_token(TokenType::LeftBrace, None);
            }
            '}' => {
                let mut closes_interpolation = false;
                if let Some(ctx) = self.templates.last_mut() && ctx.in_interpolation {
                    if ctx.brace_depth > 0 {
                        ctx.brace_depth -= 1;
                    } else {
                        ctx.in_interpolation = false;
                        closes_interpolation = true;
                    }
                }

                if closes_interpolation {
                    self.add_token(TokenType::InterpolationEnd, None);
                } else {
                    self.add_token(TokenType::RightBrace, None);
                }
            }
            ',' => self.add_token(TokenType::Comma,     None),
            ';' => self.add_token(TokenType::Semicolon, None),
            ':' => self.add_token(TokenType::Colon,     None),
            '?' => self.add_token(TokenType::Question,  None),

            '.' => {
                let token_type = if self.next_matches('.') {
                    TokenType::DotDot
                } else {
                    TokenType::Dot
                };
                self.add_token(token_type, None);
            }
            '!' => {
                let token_type = if self.matches_equal() {
                    TokenType::BangEqual
                } else {
                    TokenType::Bang
                };
                self.add_token(token_type, None);
            }
            '=' => {
                let token_type = if self.matches_equal() {
                    TokenType::EqualEqual
                } else {
                    TokenType::Equal
                };
                self.add_token(token_type, None);
            }
            '+' => {
                let token_type = if self.matches_equal() {
                    TokenType::PlusEqual
                } else {
                    TokenType::Plus
                };
                self.add_token(token_type, None);
            }
            '-' => {
                let token_type = if self.matches_equal() {
                    TokenType::MinusEqual
                } else {
                    TokenType::Minus
                };
                self.add_token(token_type, None);
            }
            '%' => {
                let token_type = if self.matches_equal() {
                    TokenType::PercentEqual
                } else {
                    TokenType::Percent
                };
                self.add_token(token_type, None);
            }
            '&' => {
                let token_type = if self.matches_equal() {
                    TokenType::AmpersandEqual
                } else {
                    TokenType::Ampersand
                };
                self.add_token(token_type, None);
            }
            '|' => {
                let token_type = if self.matches_equal() {
                    TokenType::PipeEqual
                } else {
                    TokenType::Pipe
                };
                self.add_token(token_type, None);
            }
            '^' => {
                let token_type = if self.matches_equal() {
                    TokenType::CaretEqual
                } else {
                    TokenType::Caret
                };
                self.add_token(token_type, None);
            }

            '>' => {
                let token_type = if self.matches_equal() {
                    TokenType::GreaterEqual
                } else if self.next_matches('>') {
                    if self.matches_equal() {
                        TokenType::GreaterGreaterEqual
                    } else {
                        TokenType::GreaterGreater
                    }
                } else {
                    TokenType::Greater
                };

                self.add_token(token_type, None);
            }
            '<' => {
                let token_type = if self.matches_equal() {
                    TokenType::LesserEqual
                } else if self.next_matches('<') {
                    if self.matches_equal() {
                        TokenType::LesserLesserEqual
                    } else {
                        TokenType::LesserLesser
                    }
                } else {
                    TokenType::Lesser
                };

                self.add_token(token_type, None);
            }
            '*' => {
                let token_type = if self.matches_equal() {
                    TokenType::StarEqual
                } else if self.next_matches('*') {
                    if self.matches_equal() {
                        TokenType::StarStarEqual
                    } else {
                        TokenType::StarStar
                    }
                } else {
                    TokenType::Star
                };

                self.add_token(token_type, None);
            }
            '/' => {
                if self.next_matches('/') {
                    // Comment
                    while self.lookahead() != '\n' && !self.is_at_end() {
                        self.advance();
                    } // Skips until end of line or end of file

                } else if self.next_matches('*') {
                    let mut counter = 0;
                    
                    while !self.is_at_end() {
                        if self.lookahead() == '*' && self.lookahead_next() == '/' {
                            if counter == 0 {
                                break;
                            }
                            counter -= 1;
                        } else if self.lookahead() == '/' && self.lookahead_next() == '*' {
                            counter += 1;
                        }
                        self.advance();
                    }

                    if self.is_at_end() {
                        self.report_error(
                            diagnostics,
                            self.start_line,
                            self.start_column,
                            "Unterminated block comment",
                        );
                        return;
                    }

                    self.advance(); // consumes '*'
                    self.advance(); // consumes '/'
                } else if self.matches_equal() {
                    self.add_token(TokenType::SlashEqual, None);
                } else {
                    self.add_token(TokenType::Slash, None);
                }
            }

            ' ' | '\r' | '\t' => (), // whitespace
            '\n' => (),              // newline

            // Literals
            '"' => self.string(diagnostics),
            '`' => {
                self.add_token(TokenType::TemplateStart, None);
                self.templates.push(TemplateContext {
                    in_interpolation: false,
                    brace_depth: 0,
                });
            }
            '\'' => self.char(diagnostics),
            num if num.is_ascii_digit() => self.number(diagnostics),

            letter if Self::is_alpha(letter) => self.identifier(),

            _ => self.report_error(
                diagnostics,
                self.start_line,
                self.start_column,
                "Unexpected character.",
            ),
        };
    }

    fn scan_template_text(&mut self, diagnostics: &mut Diagnostics) {
        let mut text = String::new();
        loop {
            if self.is_at_end() {
                self.report_error(
                    diagnostics,
                    self.start_line,
                    self.start_column,
                    "Unterminated interpolated string",
                );
                self.templates.pop();
                return;
            }
            let token_offset = self.current;
            let token_line = self.line;
            let token_column = self.column;
            let c = self.advance();
            if c == '`' {
                self.push_template_text(text, token_offset);
                self.tokens.push(self.make_token(
                    TokenType::TemplateEnd,
                    "`".to_string(),
                    None,
                    TokenSpan {
                        line: token_line,
                        column: token_column,
                        offset: token_offset,
                        length: self.current - token_offset,
                    },
                ));
                self.templates.pop();
                return;
            }
            if c == '$' && self.lookahead() == '{' {
                self.advance();
                self.push_template_text(text, token_offset);
                self.tokens.push(self.make_token(
                    TokenType::InterpolationStart,
                    "${".to_string(),
                    None,
                    TokenSpan {
                        line: token_line,
                        column: token_column,
                        offset: token_offset,
                        length: self.current - token_offset,
                    },
                ));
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
                self.report_error(
                    diagnostics,
                    self.start_line,
                    self.start_column,
                    "Unexpected '{' in interpolated string",
                );
                self.templates.pop();
                return;
            }
            if c == '}' {
                if self.lookahead() == '}' {
                    self.advance();
                    text.push('}');
                    continue;
                }
                self.report_error(
                    diagnostics,
                    self.start_line,
                    self.start_column,
                    "Unexpected '}' in interpolated string",
                );
                self.templates.pop();
                return;
            }
            if c == '\\' {
                if self.is_at_end() {
                    self.report_error(
                        diagnostics,
                        self.start_line,
                        self.start_column,
                        "Unterminated interpolated string",
                    );
                    self.templates.pop();
                    return;
                }
                let next = self.advance();
                text.push(Self::decode_escape(next));
                continue;
            }
            text.push(c);
        }
    }

    fn push_template_text(&mut self, text: String, end: usize) {
        if !text.is_empty() {
            let offset = self.start;
            let length = end - offset;
            self.tokens.push(self.make_token(
                TokenType::TemplateText,
                text.clone(),
                Some(Object::String(text)),
                TokenSpan {
                    line: self.start_line,
                    column: self.start_column,
                    offset,
                    length,
                },
            ));
        }
    }

    /// Scans an identifier or a keyword and adds it to the tokens vector.
    fn identifier(&mut self) {
        while Self::is_alphanumeric(self.lookahead()) {
            self.advance();
        }

        let text = self.source_file.text[self.start..self.current].to_owned();
        let token_type = get_keyword(&text).unwrap_or(TokenType::Identifier);

        if matches!(token_type, TokenType::Identifier | TokenType::SelfTerm) {
            let symbol = self.interner.borrow_mut().intern(&text);
            self.tokens.push(
                self.make_token(
                    token_type,
                    text,
                    None,
                    TokenSpan {
                        line: self.start_line,
                        column: self.start_column,
                        offset: self.start,
                        length: self.current - self.start,
                    },
                )
                .with_symbol(symbol),
            );
        } else {
            self.add_token(token_type, None);
        }
    }

    /// Scans a number literal (integer or float) and adds it to the tokens vector.
    fn number(&mut self, diagnostics: &mut Diagnostics) {
        while self.lookahead().is_ascii_digit() { self.advance(); }

        if self.lookahead() == '.' && self.lookahead_next().is_ascii_digit() {
            self.advance();

            while self.lookahead().is_ascii_digit() {
                self.advance();
            }

            let number = match self.source_file.text[self.start..self.current].parse() {
                Ok(num) => num,
                _ => {
                    self.report_error(
                        diagnostics,
                        self.start_line,
                        self.start_column,
                        "Float Overflow",
                    );
                    return;
                }
            };
            self.add_token(TokenType::Float, Some(Object::Float(number)));
        } else {
            let number = match self.source_file.text[self.start..self.current].parse() {
                Ok(num) => num,
                _ => {
                    self.report_error(
                        diagnostics,
                        self.start_line,
                        self.start_column,
                        "Integer Overflow",
                    );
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

    fn string(&mut self, diagnostics: &mut Diagnostics) {
        let mut value = String::new();
        while !self.is_at_end() {
            let c = self.advance();
            if c == '"' {
                self.tokens.push(self.make_token(
                    TokenType::String,
                    value.clone(),
                    Some(Object::String(value)),
                    TokenSpan {
                        line: self.start_line,
                        column: self.start_column,
                        offset: self.start,
                        length: self.current - self.start,
                    },
                ));
                return;
            }
            if c == '\\' {
                if self.is_at_end() {
                    break;
                }
                let escaped = self.advance();
                value.push(Self::decode_escape(escaped));
            } else {
                value.push(c);
            }
        }
        self.report_error(
            diagnostics,
            self.start_line,
            self.start_column,
            "Unterminated string",
        );
    }

    fn char(&mut self, diagnostics: &mut Diagnostics) {
        if self.is_at_end() {
            self.report_error(
                diagnostics,
                self.start_line,
                self.start_column,
                "Unterminated character",
            );
            return;
        }

        let c = self.advance();
        let value = if c == '\\' {
            if self.is_at_end() {
                self.report_error(
                    diagnostics,
                    self.start_line,
                    self.start_column,
                    "Unterminated character",
                );
                return;
            }
            Self::decode_escape(self.advance())
        } else { c };

        if self.is_at_end() || self.advance() != '\'' {
            self.report_error(
                diagnostics,
                self.start_line,
                self.start_column,
                "Unterminated or invalid character literal",
            );
            return;
        }
        self.add_token(TokenType::Char, Some(Object::Char(value)));
    }

    fn lookahead(&self) -> char {
        if self.is_at_end() { return '\0'; }
        
        self.source_file.text[self.current..]
            .chars()
            .next()
            .unwrap_or('\0')
    }

    fn lookahead_next(&self) -> char {
        self.source_file.text[self.current..]
            .chars()
            .nth(1)
            .unwrap_or('\0')
    }

    fn next_matches(&mut self, expected: char) -> bool {
        if self.lookahead() != expected {return false; }

        self.advance();
        true
    }

    fn matches_equal(&mut self) -> bool {
        self.next_matches('=')
    }

    fn advance(&mut self) -> char {
        let c = self.lookahead();
        self.current += c.len_utf8();
        if c == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        c
    }

    fn add_token(&mut self, token_type: TokenType, literal: Option<Object>) {
        let text = self.source_file.text[self.start..self.current].to_owned();
        self.tokens.push(self.make_token(
            token_type,
            text,
            literal,
            TokenSpan {
                line: self.start_line,
                column: self.start_column,
                offset: self.start,
                length: self.current - self.start,
            },
        ));
    }

    fn is_at_end(&self) -> bool {
        self.current >= self.source_file.text.len()
    }
}

/// Represents the context of a template for string interpolation.
struct TemplateContext {
    in_interpolation: bool,
    brace_depth: usize,
}

/// Represents the span or location of a token in the source code, its line, column, offset, and length.
struct TokenSpan {
    line: u32,
    column: u32,
    offset: usize,
    length: usize,
}

#[cfg(test)]
#[path = "tests/lexer.rs"]
mod tests;
