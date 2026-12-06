//! Bounded checked i64 constant-expression parser for Mini's stage-1 AOT witness.
//! Deliberately not the canonical Atto frontend.
const MAX_TOKENS: usize = 512;
const MAX_DEPTH: usize = 64;
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token { Word(String), Number(String), Punct(char), Arrow }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op { Add, Sub, Mul, Div, Rem }
#[derive(Debug, Clone, PartialEq, Eq)]
enum Expr { Literal(i64), Neg(Box<Expr>), Binary(Op, Box<Expr>, Box<Expr>) }
struct Parser { tokens: Vec<Token>, at: usize, depth: usize }

impl Parser {
    fn new(source: &str) -> Result<Self, String> {
        if source.len() > 4096 || !source.is_ascii() {
            return Err("E_MINI_STAGE1: source limit or non-ASCII input".into());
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
                b'+' | b'-' | b'*' | b'/' | b'%' | b'(' | b')' | b'{' | b'}' | b';' => {
                    i += 1; tokens.push(Token::Punct(bytes[start] as char));
                }
                _ => return Err("E_MINI_STAGE1: unsupported token".into()),
            }
            if tokens.len() > MAX_TOKENS { return Err("E_MINI_STAGE1: token budget exceeded".into()); }
        }
        Ok(Self { tokens, at: 0, depth: 0 })
    }
    fn peek(&self) -> Option<&Token> { self.tokens.get(self.at) }
    fn take(&mut self) -> Result<Token, String> {
        let t = self.tokens.get(self.at).cloned()
            .ok_or_else(|| "E_MINI_STAGE1: unexpected end of source".to_string())?;
        self.at += 1; Ok(t)
    }
    fn expect_word(&mut self, expected: &str) -> Result<(), String> {
        match self.take()? {
            Token::Word(actual) if actual == expected => Ok(()),
            _ => Err(format!("E_MINI_STAGE1: expected word {}", expected)),
        }
    }
    fn expect_punct(&mut self, expected: char) -> Result<(), String> {
        match self.take()? {
            Token::Punct(actual) if actual == expected => Ok(()),
            _ => Err(format!("E_MINI_STAGE1: expected punctuation {}", expected)),
        }
    }
    fn parse_program(mut self) -> Result<i64, String> {
        self.expect_word("fnc")?; self.expect_word("main")?;
        self.expect_punct('(')?; self.expect_punct(')')?;
        match self.take()? { Token::Arrow => (), _ => return Err("E_MINI_STAGE1: expected arrow".into()) }
        self.expect_word("int")?; self.expect_punct('{')?; self.expect_word("return")?;
        let expr = self.parse_expr(0)?;
        self.expect_punct(';')?; self.expect_punct('}')?;
        if self.at != self.tokens.len() { return Err("E_MINI_STAGE1: trailing source".into()); }
        eval(&expr)
    }
    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { return Err("E_MINI_STAGE1: expression nesting limit exceeded".into()); }
        let mut lhs = self.parse_primary()?;
        loop {
            let Some(Token::Punct(ch)) = self.peek() else { break };
            let (op, left_bp, right_bp) = match *ch {
                '+' => (Op::Add, 10, 11), '-' => (Op::Sub, 10, 11),
                '*' => (Op::Mul, 20, 21), '/' => (Op::Div, 20, 21),
                '%' => (Op::Rem, 20, 21), _ => break,
            };
            if left_bp < min_bp { break; }
            self.at += 1;
            let rhs = self.parse_expr(right_bp)?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        self.depth -= 1; Ok(lhs)
    }
    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.take()? {
            Token::Number(s) => Ok(Expr::Literal(parse_positive(&s)?)),
            Token::Punct('-') => {
                if let Some(Token::Number(s)) = self.peek() {
                    let magnitude = parse_magnitude(s)?;
                    self.at += 1;
                    if magnitude == (1_u64 << 63) { return Ok(Expr::Literal(i64::MIN)); }
                    if magnitude <= i64::MAX as u64 { return Ok(Expr::Literal(-(magnitude as i64))); }
                    return Err("E_MINI_STAGE1: integer literal out of range".into());
                }
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    self.depth -= 1;
                    return Err("E_MINI_STAGE1: expression nesting limit exceeded".into());
                }
                let inner = self.parse_primary();
                self.depth -= 1;
                Ok(Expr::Neg(Box::new(inner?)))
            }
            Token::Punct('(') => {
                let e = self.parse_expr(0)?; self.expect_punct(')')?; Ok(e)
            }
            _ => Err("E_MINI_STAGE1: expected integer expression".into()),
        }
    }
}

fn parse_magnitude(s: &str) -> Result<u64, String> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes[0] == b'_' || bytes[bytes.len()-1] == b'_' ||
       bytes.windows(2).any(|w| w == b"__") ||
       bytes.iter().enumerate().any(|(i, b)| *b == b'_' &&
          (i == 0 || i + 1 == bytes.len() || !bytes[i-1].is_ascii_digit() || !bytes[i+1].is_ascii_digit())) {
        return Err("E_MINI_STAGE1: invalid integer separator".into());
    }
    s.replace('_', "").parse::<u64>()
        .map_err(|_| "E_MINI_STAGE1: integer literal out of range".into())
}
fn parse_positive(s: &str) -> Result<i64, String> {
    i64::try_from(parse_magnitude(s)?)
        .map_err(|_| "E_MINI_STAGE1: positive integer literal out of range".into())
}
fn checked(value: Option<i64>, operation: &str) -> Result<i64, String> {
    value.ok_or_else(|| format!("E_MINI_STAGE1: checked {} failed", operation))
}
fn eval(expr: &Expr) -> Result<i64, String> {
    match expr {
        Expr::Literal(n) => Ok(*n),
        Expr::Neg(x) => checked(eval(x)?.checked_neg(), "negation overflow"),
        Expr::Binary(op, a, b) => {
            let left = eval(a)?; let right = eval(b)?;
            match op {
                Op::Add => checked(left.checked_add(right), "addition overflow"),
                Op::Sub => checked(left.checked_sub(right), "subtraction overflow"),
                Op::Mul => checked(left.checked_mul(right), "multiplication overflow"),
                Op::Div => {
                    if right == 0 { return Err("E_MINI_STAGE1: division by zero".into()); }
                    checked(left.checked_div(right), "division overflow")
                }
                Op::Rem => {
                    if right == 0 { return Err("E_MINI_STAGE1: remainder by zero".into()); }
                    if left == i64::MIN && right == -1 {
                        Ok(0)
                    } else {
                        checked(left.checked_rem(right), "remainder overflow")
                    }
                }
            }
        }
    }
}
pub fn compile_constant_program(source: &str) -> Result<i64, String> {
    Parser::new(source)?.parse_program()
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
        assert!(compile("1 % 0").unwrap_err().contains("remainder by zero"));
        assert_eq!(compile("-9223372036854775808 % -1"), Ok(0));
        assert!(compile("-9223372036854775808 / -1").is_err());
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
        ] { assert!(compile_constant_program(source).is_err(), "{}", source); }
    }
    #[test]
    fn source_and_expression_budgets_are_enforced() {
        assert!(compile_constant_program(&format!(" {}", " ".repeat(4096))).is_err());
        let nested = format!("{}1{}", "(".repeat(MAX_DEPTH + 2), ")".repeat(MAX_DEPTH + 2));
        assert!(compile(&nested).is_err());
        let too_many = std::iter::repeat_n("1", MAX_TOKENS).collect::<Vec<_>>().join("+");
        assert!(compile(&too_many).is_err());
    }
}
