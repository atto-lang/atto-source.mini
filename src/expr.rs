//! Bounded checked-i64 expression frontend for the Mini bootstrap.
//! This remains a temporary narrow grammar until canonical Atto frontend reuse.
const MAX_TOKENS: usize = 512;
const MAX_DEPTH: usize = 64;
const MAX_PARAMS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token { Word(String), Number(String), Punct(char), Arrow }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op { Add, Sub, Mul, Div }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Literal(i64),
    Param(usize),
    Neg(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub params: Vec<String>,
    pub result: Expr,
}
struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    params: Vec<String>,
}

impl Parser {
    fn new(source: &str) -> Result<Self, String> {
        if source.len() > 4096 || !source.is_ascii() {
            return Err("E_MINI_STAGE2: source limit or non-ASCII input".into());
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
                b'+' | b'-' | b'*' | b'/' | b'(' | b')' | b'{' | b'}' | b';' | b':' | b',' => {
                    i += 1;
                    tokens.push(Token::Punct(bytes[start] as char));
                }
                _ => return Err("E_MINI_STAGE2: unsupported token".into()),
            }
            if tokens.len() > MAX_TOKENS {
                return Err("E_MINI_STAGE2: token budget exceeded".into());
            }
        }
        Ok(Self { tokens, at: 0, depth: 0, params: Vec::new() })
    }

    fn peek(&self) -> Option<&Token> { self.tokens.get(self.at) }
    fn take(&mut self) -> Result<Token, String> {
        let t = self.tokens.get(self.at).cloned()
            .ok_or_else(|| "E_MINI_STAGE2: unexpected end of source".to_string())?;
        self.at += 1;
        Ok(t)
    }
    fn expect_word(&mut self, expected: &str) -> Result<(), String> {
        match self.take()? {
            Token::Word(actual) if actual == expected => Ok(()),
            _ => Err(format!("E_MINI_STAGE2: expected word {}", expected)),
        }
    }
    fn expect_punct(&mut self, expected: char) -> Result<(), String> {
        match self.take()? {
            Token::Punct(actual) if actual == expected => Ok(()),
            _ => Err(format!("E_MINI_STAGE2: expected punctuation {}", expected)),
        }
    }
    fn parse_program(mut self) -> Result<Program, String> {
        // Canonical scalar entry syntax is pub fnc main(): int.
        if matches!(self.peek(), Some(Token::Word(word)) if word == "pub") { self.at += 1; }
        self.expect_word("fnc")?;
        self.expect_word("main")?;
        self.expect_punct('(')?;
        if !matches!(self.peek(), Some(Token::Punct(')'))) {
            loop {
                let first = match self.take()? {
                    Token::Word(n) => n,
                    _ => return Err("E_MINI_STAGE2: expected parameter or type".into()),
                };
                let name = if first == "int" {
                    match self.take()? {
                        Token::Word(n) => n,
                        _ => return Err("E_MINI_STAGE2: expected type-first parameter name".into()),
                    }
                } else {
                    self.expect_punct(':')?;
                    self.expect_word("int")?;
                    first
                };
                if self.params.len() >= MAX_PARAMS || self.params.contains(&name) {
                    return Err("E_MINI_STAGE2: duplicate or excessive parameters".into());
                }
                self.params.push(name);
                match self.peek() {
                    Some(Token::Punct(',')) => { self.at += 1; }
                    Some(Token::Punct(')')) => break,
                    _ => return Err("E_MINI_STAGE2: expected comma or closing parenthesis".into()),
                }
            }
        }
        self.expect_punct(')')?;
        match self.take()? {
            Token::Arrow => self.expect_word("int")?,
            Token::Punct(':') => self.expect_word("int")?,
            _ => return Err("E_MINI_STAGE2: expected return type separator".into()),
        }
        self.expect_punct('{')?;
        self.expect_word("return")?;
        let result = self.parse_expr(0)?;
        self.expect_punct(';')?;
        self.expect_punct('}')?;
        if self.at != self.tokens.len() { return Err("E_MINI_STAGE2: trailing source".into()); }
        Ok(Program { params: self.params, result })
    }

    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            return Err("E_MINI_STAGE2: expression nesting limit exceeded".into());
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
            Token::Word(name) => self.params.iter().position(|p| p == &name)
                .map(Expr::Param)
                .ok_or_else(|| format!("E_MINI_STAGE2: unknown identifier {}", name)),
            Token::Punct('-') => {
                if let Some(Token::Number(s)) = self.peek() {
                    let magnitude = parse_magnitude(s)?;
                    self.at += 1;
                    if magnitude == (1_u64 << 63) { return Ok(Expr::Literal(i64::MIN)); }
                    if magnitude <= i64::MAX as u64 { return Ok(Expr::Literal(-(magnitude as i64))); }
                    return Err("E_MINI_STAGE2: integer literal out of range".into());
                }
                if self.depth >= MAX_DEPTH {
                    return Err("E_MINI_STAGE2: expression nesting limit exceeded".into());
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
            _ => Err("E_MINI_STAGE2: expected integer expression".into()),
        }
    }
}

fn parse_magnitude(s: &str) -> Result<u64, String> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes[0] == b'_' || bytes[bytes.len()-1] == b'_' ||
       bytes.windows(2).any(|w| w == b"__") ||
       bytes.iter().enumerate().any(|(i, b)| *b == b'_' &&
          (i == 0 || i + 1 == bytes.len() || !bytes[i-1].is_ascii_digit() || !bytes[i+1].is_ascii_digit())) {
        return Err("E_MINI_STAGE2: invalid integer separator".into());
    }
    s.replace('_', "").parse::<u64>()
        .map_err(|_| "E_MINI_STAGE2: integer literal out of range".into())
}
fn parse_positive(s: &str) -> Result<i64, String> {
    i64::try_from(parse_magnitude(s)?)
        .map_err(|_| "E_MINI_STAGE2: positive integer literal out of range".into())
}
#[cfg(test)]
fn checked(value: Option<i64>, operation: &str) -> Result<i64, String> {
    value.ok_or_else(|| format!("E_MINI_STAGE2: checked {} failed", operation))
}
#[cfg(test)]
fn eval(expr: &Expr) -> Result<i64, String> {
    match expr {
        Expr::Literal(n) => Ok(*n),
        Expr::Param(_) => Err("E_MINI_STAGE2: runtime parameter in constant evaluator".into()),
        Expr::Neg(x) => checked(eval(x)?.checked_neg(), "negation overflow"),
        Expr::Binary(op, a, b) => {
            let left = eval(a)?;
            let right = eval(b)?;
            match op {
                Op::Add => checked(left.checked_add(right), "addition overflow"),
                Op::Sub => checked(left.checked_sub(right), "subtraction overflow"),
                Op::Mul => checked(left.checked_mul(right), "multiplication overflow"),
                Op::Div => {
                    if right == 0 { return Err("E_MINI_STAGE2: division by zero".into()); }
                    checked(left.checked_div(right), "division overflow")
                }
            }
        }
    }
}

pub fn parse_program(source: &str) -> Result<Program, String> {
    Parser::new(source)?.parse_program()
}
#[cfg(test)]
pub fn compile_constant_program(source: &str) -> Result<i64, String> {
    let program = parse_program(source)?;
    if !program.params.is_empty() {
        return Err("E_MINI_STAGE2: constant profile does not accept parameters".into());
    }
    eval(&program.result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn compile(expr: &str) -> Result<i64, String> {
        compile_constant_program(&format!("fnc main() -> int {{ return {}; }}", expr))
    }
    #[test]
    fn precedence_associativity_and_parentheses() {
        assert_eq!(compile("2 + 3 * 4"), Ok(14));
        assert_eq!(compile("(2 + 3) * 4"), Ok(20));
        assert_eq!(compile("20 - 5 - 3"), Ok(12));
        assert_eq!(compile("100 / 5 / 2"), Ok(10));
        assert_eq!(compile("17 % 5"), Ok(2));
        assert_eq!(compile("-2 * (3 + 1)"), Ok(-8));
    }
    #[test]
    fn signed_boundaries_and_checked_failures() {
        assert_eq!(compile("-9223372036854775808"), Ok(i64::MIN));
        assert_eq!(compile("9223372036854775807"), Ok(i64::MAX));
        assert!(compile("9223372036854775808").is_err());
        assert_eq!(compile("1_000 + 2"), Ok(1002));
        assert!(compile("_1").is_err());
        assert!(compile("1_").is_err());
        assert!(compile("1__0").is_err());
        assert!(compile("-9223372036854775809").is_err());
        assert!(compile("9223372036854775807 + 1").unwrap_err().contains("addition overflow"));
        assert!(compile("-9223372036854775808 - 1").is_err());
        assert!(compile("3037000500 * 3037000500").is_err());
        assert!(compile("-(-9223372036854775808)").is_err());
        assert!(compile("1 / 0").unwrap_err().contains("division by zero"));
        assert!(compile("-9223372036854775808 / -1").is_err());
    }
    #[test]
    fn runtime_parameters_are_resolved_and_bounded() {
        let p = parse_program("fnc main(a:int,b:int)->int{return a+b*2;}").unwrap();
        assert_eq!(p.params, ["a", "b"]);
        assert_eq!(p.result, Expr::Binary(Op::Add, Box::new(Expr::Param(0)),
            Box::new(Expr::Binary(Op::Mul, Box::new(Expr::Param(1)), Box::new(Expr::Literal(2))))));
        assert!(parse_program("fnc main(a:int,a:int)->int{return a;}").is_err());
        assert!(parse_program("fnc main(a:int,b:bool)->int{return a;}").is_err());
        assert!(parse_program("fnc main(a:int,b:int,c:int,d:int,e:int)->int{return a;}").is_err());
        assert!(parse_program("fnc main(x:int)->int{return y;}").is_err());
    }
    #[test]
    fn unsupported_source_fails_closed() {
        for source in [
            "fnc main() -> int { return x + 1; }",
            "fnc main() -> int { return 1; } trailing",
            "fnc main() -> int { return 1; };",
            "define actor A as end",
            "fnc main() -> int { return eval(1); }",
            "fnc main() -> int { return 1 << 2; }",
            "fnc main() -> int { return 1 ** 2; }",
            "pub fnc main(): int { return 5 % 2; }",
        ] { assert!(parse_program(source).is_err(), "{}", source); }
    }
    #[test]
    fn source_and_expression_budgets_are_enforced() {
        assert!(parse_program(&format!(" {}", " ".repeat(4096))).is_err());
        let nested = format!("{}1{}", "(".repeat(MAX_DEPTH + 2), ")".repeat(MAX_DEPTH + 2));
        assert!(parse_program(&format!("fnc main()->int{{return {};}}", nested)).is_err());
        let too_many = std::iter::repeat_n("1", MAX_TOKENS).collect::<Vec<_>>().join("+");
        assert!(parse_program(&format!("fnc main()->int{{return {};}}", too_many)).is_err());
    }
}
