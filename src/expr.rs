//! Bounded scalar Atto frontend subset. Full language parsing is delegated to shared frontend work.
const MAX_TOKENS: usize = 512;
const MAX_DEPTH: usize = 64;
const MAX_PARAMS: usize = 4;
const MAX_LOCALS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token { Word(String), Number(String), Punct(char), Arrow }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op { Add, Sub, Mul, Div }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Literal(i64),
    Param(usize),
    Local(usize),
    Neg(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDecl {
    pub name: String,
    pub initializer: Expr,
    pub is_const: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub params: Vec<String>,
    pub locals: Vec<LocalDecl>,
    pub result: Expr,
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    params: Vec<String>,
    locals: Vec<LocalDecl>,
}

impl Parser {
    fn new(source: &str) -> Result<Self, String> {
        if source.len() > 4096 || !source.is_ascii() {
            return Err("E_MINI_PARSE: source limit or non-ASCII input".into());
        }
        let bytes = source.as_bytes();
        let mut i = 0;
        let mut tokens = Vec::new();
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() { i += 1; continue; }
            let start = i;
            match bytes[i] {
                b if b.is_ascii_alphabetic() || b == b'_' => {
                    i += 1;
                    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
                    tokens.push(Token::Word(source[start..i].to_owned()));
                }
                b if b.is_ascii_digit() => {
                    i += 1;
                    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') { i += 1; }
                    tokens.push(Token::Number(source[start..i].to_owned()));
                }
                b'-' if bytes.get(i + 1) == Some(&b'>') => { i += 2; tokens.push(Token::Arrow); }
                b'+' | b'-' | b'*' | b'/' | b'(' | b')' | b'{' | b'}' | b';' | b':' | b',' | b'=' => {
                    i += 1;
                    tokens.push(Token::Punct(bytes[start] as char));
                }
                _ => return Err("E_MINI_PARSE: unsupported token".into()),
            }
            if tokens.len() > MAX_TOKENS {
                return Err("E_MINI_PARSE: token budget exceeded".into());
            }
        }
        Ok(Self { tokens, at: 0, depth: 0, params: Vec::new(), locals: Vec::new() })
    }

    fn peek(&self) -> Option<&Token> { self.tokens.get(self.at) }
    fn take(&mut self) -> Result<Token, String> {
        let t = self.tokens.get(self.at).cloned()
            .ok_or_else(|| "E_MINI_PARSE: unexpected end of source".to_string())?;
        self.at += 1;
        Ok(t)
    }
    fn expect_word(&mut self, expected: &str) -> Result<(), String> {
        match self.take()? {
            Token::Word(actual) if actual == expected => Ok(()),
            _ => Err(format!("E_MINI_PARSE: expected word {}", expected)),
        }
    }
    fn expect_punct(&mut self, expected: char) -> Result<(), String> {
        match self.take()? {
            Token::Punct(actual) if actual == expected => Ok(()),
            _ => Err(format!("E_MINI_PARSE: expected punctuation {}", expected)),
        }
    }

    fn parse_program(mut self) -> Result<Program, String> {
        if matches!(self.peek(), Some(Token::Word(word)) if word == "pub") { self.at += 1; }
        self.expect_word("fnc")?;
        self.expect_word("main")?;
        self.expect_punct('(')?;
        if !matches!(self.peek(), Some(Token::Punct(')'))) {
            loop {
                let first = match self.take()? {
                    Token::Word(n) => n,
                    _ => return Err("E_MINI_PARSE: expected parameter or type".into()),
                };
                let name = if first == "int" {
                    match self.take()? {
                        Token::Word(n) => n,
                        _ => return Err("E_MINI_PARSE: expected type-first parameter name".into()),
                    }
                } else {
                    self.expect_punct(':')?;
                    self.expect_word("int")?;
                    first
                };
                if self.params.len() >= MAX_PARAMS || self.params.contains(&name) {
                    return Err("E_MINI_PARSE: duplicate or excessive parameters".into());
                }
                self.params.push(name);
                match self.peek() {
                    Some(Token::Punct(',')) => { self.at += 1; }
                    Some(Token::Punct(')')) => break,
                    _ => return Err("E_MINI_PARSE: expected comma or closing parenthesis".into()),
                }
            }
        }
        self.expect_punct(')')?;
        match self.take()? {
            Token::Arrow => self.expect_word("int")?,
            Token::Punct(':') => self.expect_word("int")?,
            _ => return Err("E_MINI_PARSE: expected return type separator".into()),
        }
        self.expect_punct('{')?;

        // Only straight-line, single-assignment scalar locals are admitted here.
        while self.starts_local_decl() {
            self.parse_local_decl()?;
        }
        self.expect_word("return")?;
        let result = self.parse_expr(0)?;
        self.expect_punct(';')?;
        self.expect_punct('}')?;
        if self.at != self.tokens.len() {
            return Err("E_MINI_PARSE: trailing source".into());
        }
        Ok(Program { params: self.params, locals: self.locals, result })
    }

    fn starts_local_decl(&self) -> bool {
        matches!(self.peek(), Some(Token::Word(word)) if word == "int" || word == "const")
    }

    fn parse_local_decl(&mut self) -> Result<(), String> {
        let is_const = if matches!(self.peek(), Some(Token::Word(word)) if word == "const") {
            self.at += 1;
            true
        } else {
            false
        };
        self.expect_word("int")?;
        let name = match self.take()? {
            Token::Word(name) => name,
            _ => return Err("E_MINI_PARSE: expected local name".into()),
        };
        if self.locals.len() >= MAX_LOCALS {
            return Err("E_MINI_PARSE: local limit exceeded".into());
        }
        if self.params.contains(&name) || self.locals.iter().any(|local| local.name == name) {
            return Err(format!("E_MINI_PARSE: duplicate binding {}", name));
        }
        self.expect_punct('=')?;
        // The binding is inserted only after its initializer is parsed:
        // self-reference and forward-reference therefore fail closed.
        let initializer = self.parse_expr(0)?;
        self.expect_punct(';')?;
        self.locals.push(LocalDecl { name, initializer, is_const });
        Ok(())
    }

    fn resolve_name(&self, name: &str) -> Option<Expr> {
        self.locals.iter().position(|local| local.name == name)
            .map(Expr::Local)
            .or_else(|| self.params.iter().position(|param| param == name).map(Expr::Param))
    }

    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err("E_MINI_PARSE: expression nesting limit exceeded".into());
        }
        let parsed = (|| {
            let mut lhs = self.parse_primary()?;
            loop {
                let Some(Token::Punct(ch)) = self.peek() else { break };
                let (op, left_bp, right_bp) = match *ch {
                    '+' => (Op::Add, 10, 11),
                    '-' => (Op::Sub, 10, 11),
                    '*' => (Op::Mul, 20, 21),
                    '/' => (Op::Div, 20, 21),
                    _ => break,
                };
                if left_bp < min_bp { break; }
                self.at += 1;
                let rhs = self.parse_expr(right_bp)?;
                lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
            }
            Ok(lhs)
        })();
        self.depth -= 1;
        parsed
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.take()? {
            Token::Number(s) => Ok(Expr::Literal(parse_positive(&s)?)),
            Token::Word(name) => self.resolve_name(&name)
                .ok_or_else(|| format!("E_MINI_PARSE: unknown identifier {}", name)),
            Token::Punct('-') => {
                if let Some(Token::Number(s)) = self.peek() {
                    let magnitude = parse_magnitude(s)?;
                    self.at += 1;
                    if magnitude == (1_u64 << 63) { return Ok(Expr::Literal(i64::MIN)); }
                    if magnitude <= i64::MAX as u64 { return Ok(Expr::Literal(-(magnitude as i64))); }
                    return Err("E_MINI_PARSE: integer literal out of range".into());
                }
                if self.depth >= MAX_DEPTH {
                    return Err("E_MINI_PARSE: expression nesting limit exceeded".into());
                }
                self.depth += 1;
                let inner = self.parse_primary();
                self.depth -= 1;
                Ok(Expr::Neg(Box::new(inner?)))
            }
            Token::Punct('(') => {
                let e = self.parse_expr(0)?;
                self.expect_punct(')')?;
                Ok(e)
            }
            _ => Err("E_MINI_PARSE: expected integer expression".into()),
        }
    }
}

fn parse_magnitude(s: &str) -> Result<u64, String> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes[0] == b'_' || bytes[bytes.len()-1] == b'_' ||
       bytes.windows(2).any(|w| w == b"__") ||
       bytes.iter().enumerate().any(|(i, b)| *b == b'_' &&
          (i == 0 || i + 1 == bytes.len() || !bytes[i-1].is_ascii_digit() || !bytes[i+1].is_ascii_digit())) {
        return Err("E_MINI_PARSE: invalid integer separator".into());
    }
    s.replace('_', "").parse::<u64>()
        .map_err(|_| "E_MINI_PARSE: integer literal out of range".into())
}
fn parse_positive(s: &str) -> Result<i64, String> {
    i64::try_from(parse_magnitude(s)?)
        .map_err(|_| "E_MINI_PARSE: positive integer literal out of range".into())
}

pub fn parse_program(source: &str) -> Result<Program, String> {
    Parser::new(source)?.parse_program()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precedence_associativity_and_parentheses() {
        let parse = |body: &str| parse_program(&format!("pub fnc main(): int {{ return {}; }}", body));
        assert!(parse("2 + 3 * 4").is_ok());
        assert!(parse("(2 + 3) * 4").is_ok());
        assert!(parse("20 - 5 - 3").is_ok());
        assert!(parse("100 / 5 / 2").is_ok());
        assert!(parse("17 % 5").is_err());
        assert!(parse("-2 * (3 + 1)").is_ok());
    }

    #[test]
    fn signed_boundaries_and_number_separators() {
        let parse = |body: &str| parse_program(&format!("pub fnc main(): int {{ return {}; }}", body));
        assert!(parse("-9223372036854775808").is_ok());
        assert!(parse("9223372036854775807").is_ok());
        assert!(parse("9223372036854775808").is_err());
        assert!(parse("1_000 + 2").is_ok());
        assert!(parse("_1").is_err());
        assert!(parse("1_").is_err());
        assert!(parse("1__0").is_err());
        assert!(parse("-9223372036854775809").is_err());
    }

    #[test]
    fn locals_are_single_assignment_and_ordered() {
        let p = parse_program("pub fnc main(): int { int x = 7; const int y = x * 6; return y; }").unwrap();
        assert_eq!(p.locals.len(), 2);
        assert!(!p.locals[0].is_const);
        assert!(p.locals[1].is_const);
        assert!(matches!(p.result, Expr::Local(1)));
        assert!(parse_program("pub fnc main(): int { int x = y; int y = 2; return x; }").is_err());
        assert!(parse_program("pub fnc main(): int { int x = 1; const int x = 2; return x; }").is_err());
        assert!(parse_program("pub fnc main(): int { int x = x + 1; return x; }").is_err());
    }

    #[test]
    fn parameters_and_locals_resolve_without_shadowing() {
        let p = parse_program("pub fnc main(int a): int { int b = a + 2; return b; }").unwrap();
        assert_eq!(p.params, ["a"]);
        assert!(matches!(p.locals[0].initializer, Expr::Binary(Op::Add, _, _)));
        assert!(parse_program("pub fnc main(a:int): int { int a = 2; return a; }").is_err());
        assert!(parse_program("pub fnc main(a:int,a:int): int { return a; }").is_err());
        assert!(parse_program("pub fnc main(a:int): int { return missing; }").is_err());
    }

    #[test]
    fn actor_and_unknown_syntax_fail_closed() {
        for source in [
            "define actor A as end",
            "pub fnc main(): int { return eval(1); }",
            "pub fnc main(): int { return 1 << 2; }",
            "pub fnc main(): int { return 1 % 2; }",
            "pub fnc main(): int { return 1 ** 2; }",
            "pub fnc main(): int { return 1; } trailing",
        ] {
            assert!(parse_program(source).is_err(), "{source}");
        }
    }
}
