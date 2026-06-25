use thiserror::Error;

#[derive(Debug, Error)]
enum ConfigError {
    #[error(
        "unexpected character at line {line}, column {col}: expected {expected}, found '{found}'"
    )]
    UnexpectedCharacter {
        line: usize,
        col: usize,
        expected: String,
        found: String,
    },
    #[error("unterminated string starting at line {line}, column {col}")]
    UnterminatedString { line: usize, col: usize },
    #[error("invalid number at line {line}, column {col}: {detail}")]
    InvalidNumber {
        line: usize,
        col: usize,
        detail: String,
    },
    #[error("expected {expected} at line {line}, column {col}, found {found}")]
    ExpectedToken {
        line: usize,
        col: usize,
        expected: String,
        found: String,
    },
    #[error("missing value for key '{key}' at line {line}, column {col}")]
    MissingValue {
        line: usize,
        col: usize,
        key: String,
    },
    #[error("schema violation at line {line}: key '{key}' expected type {expected}, found {found}")]
    SchemaViolation {
        line: usize,
        key: String,
        expected: String,
        found: String,
    },
    #[error("missing required key '{key}'")]
    MissingRequiredKey { key: String },
    #[error("key '{key}' has value {value} which is outside range {min} to {max}")]
    ValueOutOfRange {
        key: String,
        value: String,
        min: i64,
        max: i64,
    },
    #[error("unknown key '{key}' at line {line}")]
    UnkownKey { key: String, line: usize },
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug)]
enum TokenKind {
    Equal,
    Newline,
    Str(String),
    Int(i64),
    Float(f64),
    Comment(String),
    Boolean(bool),
    Identifier(String),
    TableHeader(String),
}

#[derive(Debug)]
struct SpannedToken {
    kind: TokenKind,
    line: usize,
    col: usize,
}

#[derive(Debug)]
struct Lexer {
    input: Vec<u8>,
    pos: usize,
    line: usize,
    col: usize,
}

impl Lexer {
    fn new(input: &str) -> Self {
        Self {
            input: input.as_bytes().to_vec(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    fn current(&self) -> Option<u8> {
        if self.pos < self.input.len() {
            Some(self.input[self.pos])
        } else {
            None
        }
    }

    fn advance(&mut self) {
        if self.pos < self.input.len() {
            if self.input[self.pos] == b'\n' {
                self.col = 0;
                self.line += 1
            } else {
                self.col += 1;
            }
            self.pos += 1;
        }
    }

    fn read_string(&mut self) -> Result<(String, usize, usize), ConfigError> {
        let start_line = self.line;
        let start_col = self.col;

        // consume the opening
        self.advance();

        let mut result = String::new();

        loop {
            match self.current() {
                None => {
                    return Err(ConfigError::UnterminatedString {
                        line: self.line,
                        col: self.col,
                    });
                }

                // consume closing "
                Some(b'"') => {
                    self.advance();
                    return Ok((result, start_line, start_col));
                }

                Some(b'\\') => {
                    self.advance(); // consume the backslash
                    match self.current() {
                        Some(b'"') => {
                            result.push('"');
                            self.advance();
                        }
                        Some(b'\\') => {
                            result.push('\\');
                            self.advance();
                        }
                        Some(b'n') => {
                            result.push('\n');
                            self.advance();
                        }
                        Some(b't') => {
                            result.push('\t');
                            self.advance();
                        }
                        Some(b'r') => {
                            result.push('\r');
                            self.advance();
                        }
                        _ => {
                            let found = match self.current() {
                                Some(b) => (b as char).to_string(),
                                None => String::from("end of input"),
                            };
                            return Err(ConfigError::UnexpectedCharacter {
                                line: self.line,
                                col: self.col,
                                expected: "valid escape sequence".to_string(),
                                found,
                            });
                        }
                    }
                }

                Some(c) => {
                    result.push(c as char);
                    self.advance();
                }
            }
        }
    }

    fn read_number(&mut self) -> Result<(TokenKind, usize, usize), ConfigError> {
        let start_line = self.line;
        let start_col = self.col;
        let mut s = String::new();
        let mut has_dot = false;

        // optional minus sign
        if let Some(b'-') = self.current() {
            s.push('-');
            self.advance();
        }

        loop {
            match self.current() {
                Some(c @ b'0'..=b'9') => {
                    s.push(c as char);
                    self.advance();
                }
                Some(b'.') => {
                    if has_dot {
                        return Err(ConfigError::InvalidNumber {
                            line: self.line,
                            col: self.col,
                            detail: "multiple decimal points".to_string(),
                        });
                    }
                    has_dot = true;
                    s.push('.');
                    self.advance();
                }
                _ => break,
            }
        }

        if has_dot {
            // parse as f64
            let val: f64 = match s.parse() {
                Ok(v) => v,
                Err(_) => {
                    return Err(ConfigError::InvalidNumber {
                        line: self.line,
                        col: self.col,
                        detail: format!("can not parse {} as float", s),
                    });
                }
            };
            Ok((TokenKind::Float(val), start_line, start_col))
        } else {
            // parse as i64
            let val: i64 = match s.parse() {
                Ok(v) => v,
                Err(_) => {
                    return Err(ConfigError::InvalidNumber {
                        line: self.line,
                        col: self.col,
                        detail: format!("can not parse {} as integer", s),
                    });
                }
            };
            Ok((TokenKind::Int(val), start_line, start_col))
        }
    }

    fn read_identifier(&mut self) -> (String, usize, usize) {
        let start_line = self.line;
        let start_col = self.col;
        let mut result = String::new();

        while let Some(c) = self.current() {
            if is_alpha(c) || is_digit(c) || c == b'_' || c == b'-' {
                result.push(c as char);
                self.advance();
            } else {
                break;
            }
        }
        (result, start_line, start_col)
    }

    fn skip_whitespace_inline(&mut self) {
        while let Some(c) = self.current() {
            if c == b' ' || c == b'\t' {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn read_comment(&mut self) -> Result<String, ConfigError> {
        self.advance();
        let mut result = String::new();
        while let Some(c) = self.current() {
            if c == b'\n' {
                break;
            }
            result.push(c as char);
            self.advance();
        }
        Ok(result)
    }

    fn read_table_header(&mut self) -> Result<(String, usize, usize), ConfigError> {
        let start_line = self.line;
        let start_col = self.col;
        self.advance();

        let mut dotted = String::new();
        self.skip_whitespace_inline();

        while let Some(c) = self.current() {
            match c {
                b']' => {
                    self.advance();
                    return Ok((dotted, start_line, start_col));
                }
                b'.' => {
                    dotted.push('.');
                    self.advance();
                    self.skip_whitespace_inline();
                }
                b'\n' => {
                    return Err(ConfigError::UnterminatedString {
                        line: start_line,
                        col: start_col,
                    });
                }
                b' ' | b'\t' => {
                    self.advance();
                }
                _ => {
                    if is_alpha(c) || is_digit(c) || c == b'_' || c == b'-' {
                        dotted.push(c as char);
                        self.advance();
                    } else {
                        return Err(ConfigError::UnexpectedCharacter {
                            line: self.line,
                            col: self.col,
                            expected: "table, key of ']'".to_string(),
                            found: (c as char).to_string(),
                        });
                    }
                }
            }
        }

        Err(ConfigError::UnterminatedString {
            line: start_line,
            col: start_col,
        })
    }
}

fn is_alpha(b: u8) -> bool {
    b.is_ascii_alphabetic()
}

fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}

enum TomValue {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Table(Vec<(String, TomValue)>),
}

fn dispaly(value: &TomValue) -> String {
    match value {
        TomValue::String(s) => format!("\"{}\"", s),
        TomValue::Integer(n) => format!("{}", n),
        TomValue::Float(f) => format!("{}", f),
        TomValue::Boolean(b) => format!("{}", b),
        TomValue::Table(pairs) => {
            let mut result = String::from("{");
            let mut first = true;
            for (k, v) in pairs {
                if !first {
                    result.push_str(", ");
                }
                result.push_str(&format!("{}: {}", k, dispaly(v)));
                first = false;
            }
            result.push('}');
            result
        }
    }
}

fn main() {
    todo!();
}
