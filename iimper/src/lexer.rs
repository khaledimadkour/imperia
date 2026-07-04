use crate::{
    Imperia,
    token::{Object, Token},
    token_type::{TokenType, get_keyword}
};

/// A Lexer holds the internal state while processing the text to recognise and extract the tokens
pub struct Lexer {
    source:  Vec<char>,
    tokens:  Vec<Token>,
    start:   usize,
    current: usize,
    line:    u32
}

impl Lexer {
    pub fn new(source: Vec<char>) -> Self {
        Lexer { source, tokens: vec![], start: 0, current: 0, line: 1 }
    }

    pub fn scan_tokens(mut self, imperia: &mut Imperia) -> Vec<Token> {

        while !self.is_at_end() {
            self.start = self.current;
            self.scan_token(imperia);
        }

        self.tokens.push(Token::new(TokenType::EOF, String::from(""), Option::None, self.line));
        self.tokens
    }

    fn scan_token(&mut self, imperia: &mut Imperia) {

        let current_char: char = self.advance();

        match current_char {
            '(' => self.add_token(TokenType::LeftParen,    None),
            ')' => self.add_token(TokenType::RightParen,   None),
            '{' => self.add_token(TokenType::LeftBrace,    None),
            '}' => self.add_token(TokenType::RightBrace,   None),
            ',' => self.add_token(TokenType::Comma,        None),
            '.' => self.add_token(TokenType::Dot,          None),
            ';' => self.add_token(TokenType::Semicolon,    None),
            ':' => self.add_token(TokenType::Colon,        None),
            '?' => self.add_token(TokenType::Question,     None),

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
                        imperia.error(self.line, "Unterminated block comment");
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
            '"' | '`' => self.string(imperia),
            '\'' => self.char(imperia),
            num if Self::is_digit(num) => {self.number(imperia)},
            
            letter if Self::is_alpha(letter) => {self.identifier()},

            _ => imperia.error(self.line, "Unexpected character.")
        };
    }

    fn identifier(&mut self) {
        while Self::is_alphanumeric(self.lookahead()) {self.advance();}

        let text: String = self.source[self.start..self.current].iter().collect();
        let token_type = get_keyword(&text).unwrap_or(TokenType::Identifier);

        self.add_token(token_type, None);
    }

    fn number(&mut self, imperia: &mut Imperia) {
        while Self::is_digit(self.lookahead()) { self.advance(); }

        if self.lookahead() == '.' && Self::is_digit(self.lookahead_next()) {
            self.advance();

            while Self::is_digit(self.lookahead()) {
                self.advance();
            }

            let number = match self.source[self.start..self.current].into_iter().collect::<String>().parse() {
                Ok(num) => num,
                _ => {
                    imperia.error(self.line, "Float Overflow");
                    return;
                }
            };
            self.add_token(TokenType::Float, Some(Object::Float(number)));
        } else {
            let number = match self.source[self.start..self.current].into_iter().collect::<String>().parse() {
                Ok(num) => num,
                _ => {
                    imperia.error(self.line, "Integer Overflow");
                    return;
                }
            };
            self.add_token(TokenType::Integer, Some(Object::Integer(number)));
        }
    }

    fn is_alpha(char: char) -> bool {
        (char >= 'a' && char <= 'z') ||
        (char >= 'A' && char <= 'Z') ||
        char == '_'
    }

    fn is_alphanumeric(char: char) -> bool {
        Self::is_alpha(char) || Self::is_digit(char)
    }

    fn is_digit(char: char) -> bool {
        char >= '0' && char <= '9'
    }

    fn string(&mut self, imperia: &mut Imperia) {
        while self.lookahead() != '"' && self.lookahead() != '`' && !self.is_at_end() {
            if self.lookahead() == '\n' {self.line += 1;}
            self.advance();
        }

        if self.is_at_end() {
            imperia.error(self.line, "Unterminated string");
            return;
        }

        self.advance();

        let value: String = self.source[self.start+1..self.current-1].into_iter().collect();
        self.add_token(TokenType::String, Some(Object::String(value)));
    }

    fn char(&mut self, imperia: &mut Imperia) {
        if self.is_at_end() {
            imperia.error(self.line, "Unterminated character");
            return;
        }
        let value = self.advance();
        if self.is_at_end() || self.advance() != '\'' {
            imperia.error(self.line, "Unterminated or invalid character literal");
            return;
        }
        self.add_token(TokenType::Char, Some(Object::Char(value)));
    }

    fn lookahead(&self) -> char {
        if self.is_at_end() {return '\0'}
        *self.source.iter().nth(self.current).unwrap()
    }

    fn lookahead_next(&self) -> char {
        if self.current+1 >= self.source.len() {return '\0'}
        *self.source.iter().nth(self.current+1).unwrap()
    }

    fn next_matches(&mut self, expected: char) -> bool {
        if self.is_at_end() {return false}
        if *self.source.iter().nth(self.current).unwrap() != expected {
            return false
        }

        self.current += 1;
        true
    }

    fn advance(&mut self) -> char {
        let c = *self.source.iter().nth(self.current).unwrap();
        self.current += 1;
        c
    }

    fn add_token(&mut self, token_type: TokenType, literal: Option<Object>) {
        let text = &self.source[self.start..self.current];
        self.tokens.push(Token::new(token_type, text.into_iter().collect(), literal, self.line));
    }

    fn is_at_end(&self) -> bool {
        self.current >= self.source.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token_type::TokenType;

    fn scan(source: &str) -> (Vec<Token>, bool) {
        let mut imperia = Imperia { had_error: false };
        let lexer = Lexer::new(source.chars().collect());
        let tokens = lexer.scan_tokens(&mut imperia);
        (tokens, imperia.had_error)
    }

    fn types_of(tokens: &[Token]) -> Vec<TokenType> {
        tokens.iter().map(|t| t.token_type()).collect() // needs token_type to be pub(crate) or a getter
    }

    #[test]
    fn single_char_tokens() {
        let (tokens, had_error) = scan("(){},.;:?");
        assert!(!had_error);
        assert_eq!(tokens.len(), 10); // 9 + EOF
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
        // regression test: this used to silently succeed as Char('a')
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
        // regression test: this used to panic via .unwrap()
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
        // regression test for CharTerm/Char naming collision
        let (tokens, _) = scan("Char 'x'");
        let ts = types_of(&tokens);
        assert_eq!(ts[0], TokenType::CharTerm);
        assert_eq!(ts[1], TokenType::Char);
    }

    #[test]
    fn unicode_identifier_and_string_are_safe() {
        // regression test for the original byte/char slicing bug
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
}