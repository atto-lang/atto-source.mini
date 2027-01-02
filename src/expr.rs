//! Bounded actor-free scalar frontend subset with pure named function calls.
const MAX_TOKENS: usize = 512;
const MAX_DEPTH: usize = 64;
pub(crate) const MAX_ENTRY_PARAMS: usize = 4;
pub(crate) const MAX_HELPER_PARAMS: usize = 5;
// An internal helper receives the same trailing result pointer but may use
// one more scalar argument than the externally callable entry.
pub(crate) fn parameter_limit(entry: bool) -> usize {
    if entry { MAX_ENTRY_PARAMS } else { MAX_HELPER_PARAMS }
}
const MAX_LOCALS: usize = 64;
const MAX_FUNCTIONS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token { ElseDo, Selector(String), EqEq, NotEq, LessEq, GreaterEq, ShiftLeft, ShiftRight, AndAnd, OrOr, BorrowBang, DropBang, Transfer, CopyBang, Word(String), Number(String), Punct(char), Arrow }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare { Eq, Ne, Lt, Le, Gt, Ge }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logic { And, Or }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Predicate<T> {
    Compare(Compare, T, T),
    Logic(Logic, Box<Predicate<T>>, Box<Predicate<T>>),
}
impl<T> Predicate<T> {
    pub fn try_map<U, E>(&self, map: &mut impl FnMut(&T) -> Result<U, E>) -> Result<Predicate<U>, E> {
        Ok(match self {
            Self::Compare(op, a, b) => Predicate::Compare(*op, map(a)?, map(b)?),
            Self::Logic(op, a, b) => Predicate::Logic(*op, Box::new(a.try_map(map)?), Box::new(b.try_map(map)?)),
        })
    }
    pub fn for_each_operand(&self, visit: &mut impl FnMut(&T)) {
        match self {
            Self::Compare(_, a, b) => { visit(a); visit(b); }
            Self::Logic(_, a, b) => { a.for_each_operand(visit); b.for_each_operand(visit); }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guard<T> {
    Bind(usize),
    Drop(usize),
    Test(Predicate<T>),
    Return(T),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op { Add, Sub, Mul, Div, BitAnd, ShiftLeft, ShiftRight }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Literal(i64), Param(usize), Local(usize), Call(String, Vec<Expr>),
    Neg(Box<Expr>), Binary(Op, Box<Expr>, Box<Expr>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDecl { pub write_to: Option<usize>, pub loan: Option<crate::ownership::AccessKind>, pub transfer: bool, pub name: String, pub initializer: Expr, pub is_const: bool }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionDecl {
    pub guards: Vec<Guard<Expr>>,
    // (number of locals already initialized, local slot), in source order.
    pub drops: Vec<(usize, usize)>,
    pub name: String, pub params: Vec<String>, pub locals: Vec<LocalDecl>, pub result: Expr,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program { pub functions: Vec<FunctionDecl>, pub entry: usize }

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImportKind { Function, Namespace, Module }

struct SharedUnit {
    selector: &'static str,
    name: &'static str,
    kind: ImportKind,
    source: &'static str,
    exports: &'static [(&'static str, usize)],
}
const SHARED_UNITS: &[SharedUnit] = &[
    SharedUnit {
        selector: "core.budget_growth_v2",
        name: "budget_growth_v2",
        kind: ImportKind::Module,
        source: include_str!("../library/core/budget_growth_v2.atto"),
        exports: &[("plan", 5)],
    },
    SharedUnit {
        selector: "core.html_text_width_v1",
        name: "html_text_width_v1",
        kind: ImportKind::Module,
        source: include_str!("../library/core/html_text_width_v1.atto"),
        exports: &[("octet_width", 1), ("checked_step", 3)],
    },
    SharedUnit {
        selector: "core.identity",
        name: "identity",
        kind: ImportKind::Namespace,
        source: include_str!("../library/core/identity.atto"),
        exports: &[("identity", 1)],
    },
    SharedUnit {
        selector: "core.perf_ids",
        name: "PerfIds",
        kind: ImportKind::Module,
        source: include_str!("../library/core/perf_ids.atto"),
        exports: &[("future_waiter_notify", 0), ("map_set", 0), ("map_get_optional", 0), ("map_delete", 0)],
    },
    SharedUnit {
        selector: "core.u32_endian",
        name: "u32_endian",
        kind: ImportKind::Namespace,
        source: include_str!("../library/core/u32_endian.atto"),
        exports: &[("u32_low8", 1), ("u32_lane1", 1), ("u32_lane2", 1), ("u32_lane3", 1), ("u32_pack_le", 4), ("u32_pack_be", 4)],
    },
];

struct Imported {
    binding: String,
    kind: ImportKind,
    unit: &'static SharedUnit,
}

struct Parser { import: Option<Imported>, tokens: Vec<Token>, at: usize, depth: usize, params: Vec<String>, locals: Vec<LocalDecl> }

impl Parser {
    fn new(source: &str) -> Result<Self, String> {
        if source.len() > 4096 || !source.is_ascii() {
            return Err("E_MINI_PARSE: source limit or non-ASCII input".into());
        }
        let bytes=source.as_bytes(); let mut i=0; let mut tokens=Vec::new();
        while i<bytes.len() {
            if bytes[i].is_ascii_whitespace(){i+=1;continue;}
            let start=i;
            match bytes[i] {
                quote @ (b'"' | b'\'') => {
                    i+=1;
                    while i<bytes.len() && bytes[i]!=quote {
                        if !bytes[i].is_ascii_alphanumeric() && !matches!(bytes[i],b'_'|b'.') {
                            return Err("E_MINI_IMPORT: invalid builtin selector".into());
                        }
                        i+=1;
                    }
                    if i==bytes.len(){return Err("E_MINI_IMPORT: unterminated selector".into());}
                    tokens.push(Token::Selector(source[start+1..i].into()));
                    i+=1;
                }
                b if b.is_ascii_alphabetic()||b==b'_' => {
                    i+=1; while i<bytes.len()&&(bytes[i].is_ascii_alphanumeric()||bytes[i]==b'_'){i+=1;}
                    let word=&source[start..i];
                    // Preserve the same-line marker without stealing a nested prefix "do if".
                    if word == "do" && matches!(tokens.last(), Some(Token::Word(w)) if w == "else")
                        && source[..start].trim_end_matches([' ', '\t']).ends_with("else") {
                        let next = source[i..].trim_start_matches([' ', '\t'])
                            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next();
                        if !matches!(next, Some("if" | "ifnot" | "unless")) {
                            tokens.pop();
                            tokens.push(Token::ElseDo);
                            continue;
                        }
                    }
                    if word=="if" && matches!(tokens.last(),Some(Token::Word(w)) if w=="else")
                        && source[..start].rsplit_once("else").is_some_and(|(_,gap)|!gap.contains('\n')) {
                        tokens.pop();
                        tokens.push(Token::Word("elif".into()));
                        continue;
                    }
                    if matches!(word,"drop"|"take"|"move"|"copy"|"borrow") && bytes.get(i)==Some(&b'!') {
                        i+=1;
                        if !bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                            return Err(format!("E_MINI_PARSE: expected whitespace after {word}!"));
                        }
                        tokens.push(match word {
                            "borrow"=>Token::BorrowBang, "drop"=>Token::DropBang, "copy"=>Token::CopyBang, _=>Token::Transfer,
                        });
                    } else {
                        // A name after a dot is never a type and keeps its spelling.
                        let qualified=tokens.last()==Some(&Token::Punct('.'));
                        tokens.push(Token::Word(if !qualified && matches!(word,"i64"|"int64") {"int"} else {word}.to_owned()));
                    }
                }
                b if b.is_ascii_digit() => {
                    i+=1; while i<bytes.len()&&(bytes[i].is_ascii_digit()||bytes[i]==b'_'){i+=1;}
                    tokens.push(Token::Number(source[start..i].to_owned()));
                }
                b'/' if bytes.get(i+1)==Some(&b'/') => {
                    while i < bytes.len() && bytes[i] != b'\n' { i += 1; }
                }
                b'=' if bytes.get(i+1)==Some(&b'=') => {i+=2;tokens.push(Token::EqEq);}
                b'!' if bytes.get(i+1)==Some(&b'=') => {i+=2;tokens.push(Token::NotEq);}
                b'<' if bytes.get(i..i+3)==Some(b"<<<") => {i+=3;tokens.push(Token::ShiftLeft);}
                b'>' if bytes.get(i..i+3)==Some(b">>>") => {i+=3;tokens.push(Token::ShiftRight);}
                b'<' if bytes.get(i+1)==Some(&b'=') => {i+=2;tokens.push(Token::LessEq);}
                b'>' if bytes.get(i+1)==Some(&b'=') => {i+=2;tokens.push(Token::GreaterEq);}
                b'&' if bytes.get(i+1)==Some(&b'&') => {i+=2;tokens.push(Token::AndAnd);}
                b'|' if bytes.get(i+1)==Some(&b'|') => {i+=2;tokens.push(Token::OrOr);}
                b'-' if bytes.get(i+1)==Some(&b'>') => {i+=2;tokens.push(Token::Arrow);}
                b'^'|b'&'|b'+'|b'-'|b'*'|b'/'|b'('|b')'|b'{'|b'}'|b';'|b':'|b','|b'='|b'.'|b'<'|b'>' => {
                    i+=1;tokens.push(Token::Punct(bytes[start] as char));
                }
                _=>return Err("E_MINI_PARSE: unsupported token".into()),
            }
            if tokens.len()>MAX_TOKENS{return Err("E_MINI_PARSE: token budget exceeded".into());}
        }
        Ok(Self{import:None,tokens,at:0,depth:0,params:Vec::new(),locals:Vec::new()})
    }
    fn peek(&self)->Option<&Token>{self.tokens.get(self.at)}
    fn take(&mut self)->Result<Token,String>{
        let t=self.tokens.get(self.at).cloned().ok_or_else(||"E_MINI_PARSE: unexpected end".to_string())?;
        self.at+=1;Ok(t)
    }
    fn expect_word(&mut self,w:&str)->Result<(),String>{
        match self.take()?{Token::Word(x) if x==w=>Ok(()),_=>Err(format!("E_MINI_PARSE: expected word {w}"))}
    }
    /// The one value type of this profile. Other widths are refused by name.
    fn expect_int(&mut self)->Result<(),String>{
        match self.take()?{
            Token::Word(x) if x=="int"=>Ok(()),
            Token::Word(x) if primitive(&x)=>Err(format!("E_MINI_TYPE: unsupported primitive type {x}")),
            _=>Err("E_MINI_PARSE: expected word int".into()),
        }
    }
    fn expect_punct(&mut self,p:char)->Result<(),String>{
        match self.take()?{Token::Punct(x) if x==p=>Ok(()),_=>Err(format!("E_MINI_PARSE: expected punctuation {p}"))}
    }
    fn check_binding(&self, name: &str) -> Result<(),String> {
        if self.import.as_ref().is_some_and(|import| import.binding==name) {
            return Err("E_MINI_IMPORT: imported binding collision".into());
        }
        if primitive(name) {
            return Err(format!("E_MINI_PARSE: reserved primitive type name {name}"));
        }
        Ok(())
    }

    fn registered_import(&mut self) -> Result<(),String> {
        self.expect_word("import")?;
        let kind = match self.peek() {
            Some(Token::Word(w)) if w == "fnc" => { self.at += 1; ImportKind::Function }
            Some(Token::Word(w)) if w == "module" => { self.at += 1; ImportKind::Module }
            Some(Token::Word(w)) if w == "namespace" || w == "ns" => { self.at += 1; ImportKind::Namespace }
            _ => ImportKind::Namespace,
        };
        let Token::Word(export) = self.take()? else {
            return Err("E_MINI_IMPORT: expected export name".into());
        };
        let binding = if matches!(self.peek(),Some(Token::Word(w)) if w=="as") {
            self.at+=1;
            let Token::Word(alias)=self.take()? else {
                return Err("E_MINI_IMPORT: expected import alias".into());
            };
            alias
        } else { export.clone() };
        self.expect_word("from")?;
        let selector = match self.take()? {
            Token::Selector(s) => s,
            Token::Word(layer) => {
                self.expect_punct('.')?;
                let Token::Word(unit)=self.take()? else {
                    return Err("E_MINI_IMPORT: expected unit name".into());
                };
                format!("{layer}.{unit}")
            }
            _ => return Err("E_MINI_IMPORT: expected builtin selector".into()),
        };
        self.expect_punct(';')?;
        match selector.split_once('.') {
            Some(("alloc",_)) => return Err("E_MINI_PROFILE: alloc requires an explicit allocator provider; none registered".into()),
            Some(("std",_)) => return Err("E_MINI_PROFILE: std requires a hosted target and a registered hosted unit".into()),
            _ => {}
        }
        let unit = SHARED_UNITS.iter().find(|unit| unit.selector == selector)
            .ok_or("E_MINI_IMPORT: unregistered library unit or export")?;
        let valid = export == unit.name && match unit.kind {
            ImportKind::Namespace => kind == ImportKind::Namespace ||
                (kind == ImportKind::Function && unit.exports.len() == 1 && unit.exports[0].0 == unit.name),
            ImportKind::Module => kind == ImportKind::Module,
            ImportKind::Function => false,
        };
        if !valid {
            return Err("E_MINI_IMPORT: unregistered library unit or export".into());
        }
        if reserved(&binding) {
            return Err("E_MINI_IMPORT: invalid binding".into());
        }
        self.import=Some(Imported { binding, kind, unit });
        Ok(())
    }

    fn parse_program(self)->Result<Program,String>{
        let functions = match &self.import {
            Some(import) => Self::shared_functions(import.unit)?,
            None => Vec::new(),
        };
        let functions=self.parse_functions(functions)?;
        let entry=functions.iter().position(|f|f.name=="main").ok_or("E_MINI_PARSE: missing main function")?;
        Ok(Program{functions,entry})
    }
    fn shared_functions(unit: &SharedUnit) -> Result<Vec<FunctionDecl>, String> {
        let mut parser = Parser::new(unit.source)?;
        // A registered module is one closed source unit. The importer owns its
        // namespace; user code receives only the registered member names.
        if unit.kind == ImportKind::Module {
            parser.expect_word("define")?;
            parser.expect_word("module")?;
            parser.expect_word(unit.name)?;
            parser.expect_word("as")?;
            if parser.tokens.pop() != Some(Token::Word("end".into())) {
                return Err("E_MINI_IMPORT: registered module is not closed".into());
            }
        }
        let functions = parser.parse_functions(Vec::new())?;
        if functions.len() != unit.exports.len() || functions.iter().zip(unit.exports)
            .any(|(function, (name, arity))| function.name != *name || function.params.len() != *arity) {
            return Err("E_MINI_IMPORT: registered source differs from its export contract".into());
        }
        Ok(functions)
    }

    fn parse_functions(mut self,mut functions:Vec<FunctionDecl>)->Result<Vec<FunctionDecl>,String>{
        while self.at<self.tokens.len(){
            if functions.len()>=MAX_FUNCTIONS{return Err("E_MINI_PARSE: function limit exceeded".into());}
            if matches!(self.peek(),Some(Token::Word(w)) if w=="pub"){self.at+=1;}
            self.expect_word("fnc")?;
            let name=match self.take()?{Token::Word(n)=>n,_=>return Err("E_MINI_PARSE: expected function name".into())};
            self.check_binding(&name)?;
            if functions.iter().any(|f:&FunctionDecl|f.name==name){return Err(format!("E_MINI_PARSE: duplicate function {name}"));}
            self.params.clear();self.locals.clear();
            self.expect_punct('(')?;
            if !matches!(self.peek(),Some(Token::Punct(')'))){
                loop{
                    let first=match self.take()?{Token::Word(n)=>n,_=>return Err("E_MINI_PARSE: expected parameter or type".into())};
                    let param=if primitive(&first){self.at-=1;self.expect_int()?;match self.take()?{Token::Word(n)=>n,_=>return Err("E_MINI_PARSE: expected parameter name".into())}}
                    else{self.expect_punct(':')?;self.expect_int()?;first};
                    self.check_binding(&param)?;
                    if self.params.len()>=parameter_limit(name=="main")||self.params.contains(&param){return Err("E_MINI_PARSE: duplicate or excessive parameters".into());}
                    self.params.push(param);
                    match self.peek(){Some(Token::Punct(','))=>self.at+=1,Some(Token::Punct(')'))=>break,_=>return Err("E_MINI_PARSE: expected comma or )".into())}
                }
            }
            self.expect_punct(')')?;
            match self.take()?{Token::Arrow=>self.expect_int()?,Token::Punct(':')=>self.expect_int()?,_=>return Err("E_MINI_PARSE: expected return type".into())}
            self.expect_punct('{')?;
            let mut drops=Vec::new();
            loop {
                if matches!(self.tokens.get(self.at+1), Some(Token::Punct('.'))) {
                    self.parse_view_write()?;
                    continue;
                }
                if self.starts_local_decl(){self.parse_local_decl()?;continue;}
                if self.peek()!=Some(&Token::DropBang){break;}
                self.at+=1;
                let Token::Word(name)=self.take()? else {
                    return Err("E_MINI_PARSE: drop! requires a local name".into());
                };
                self.expect_punct(';')?;
                let Some(Expr::Local(slot))=self.resolve_name(&name) else {
                    return Err(format!("E_MINI_OWNERSHIP: expected an initialized local, got {name}"));
                };
                drops.push((self.locals.len(),slot));
            }
            let mut guards = Vec::new();
            let result = self.return_tree(&mut guards, 0)?;
            self.expect_punct('}')?;
            functions.push(FunctionDecl{guards,drops,name,params:self.params.clone(),locals:self.locals.clone(),result});
        }
        Ok(functions)
    }
    fn scoped_arm(&mut self, guards: &mut Vec<Guard<Expr>>, depth: usize) -> Result<Expr,String> {
        let base = self.locals.len();
        let value = self.return_tree(guards, depth)?;
        // Retain unique SSA slots, but retire the names before the sibling.
        for (i, local) in self.locals.iter_mut().enumerate().skip(base) {
            local.name = format!("$closed{i}");
        }
        Ok(value)
    }

    // Emit tests in preorder. A completed true arm begins the nearest
    // pending false arm. The last leaf is the function's final result.
    fn return_tree(&mut self, guards: &mut Vec<Guard<Expr>>, depth: usize) -> Result<Expr,String> {
        if depth >= MAX_DEPTH { return Err("E_MINI_PARSE: guard depth exceeded".into()); }
        let mut chained = false;
        let mut opener = None;
        loop {
            if !chained { loop {
                let slot = self.locals.len();
                if self.starts_local_decl() {
                    self.parse_local_decl()?;
                } else if matches!(self.tokens.get(self.at+1), Some(Token::Punct('.'))) {
                    self.parse_view_write()?;
                } else if self.peek() == Some(&Token::DropBang) {
                    self.at += 1;
                    let Token::Word(name) = self.take()? else {
                        return Err("E_MINI_PARSE: expected local name".into());
                    };
                    let Some(Expr::Local(owner)) = self.resolve_name(&name) else {
                        return Err("E_MINI_OWNERSHIP: unknown local".into());
                    };
                    self.expect_punct(';')?;
                    guards.push(Guard::Drop(owner));
                    continue;
                } else { break; }
                guards.push(Guard::Bind(slot));
            }}
            if !chained && !matches!(self.peek(), Some(Token::Word(w)) if w=="if") { break; }
            self.at += 1;
            let predicate = self.parse_predicate(0, 0)?;
            let imperative = match self.take()? {
                Token::Word(w) if w == "do" => true,
                Token::Word(w) if w == "then" => false, // migration spelling
                _ => return Err("E_MINI_PARSE: expected do".into()),
            };
            if opener.replace(imperative).is_some_and(|prior| prior != imperative) {
                return Err("E_MINI_PARSE: inconsistent conditional arm opener".into());
            }
            guards.push(Guard::Test(predicate));
            let yes = self.scoped_arm(guards,depth+1)?;
            guards.push(Guard::Return(yes));
            chained = matches!(self.peek(),Some(Token::Word(w)) if w=="elif" || w=="elseif");
            if chained { continue; }
            if (imperative && self.peek() == Some(&Token::ElseDo))
                || matches!(self.peek(),Some(Token::Word(w)) if w=="else") {
                self.at += 1;
                let no = self.scoped_arm(guards,depth+1)?;
                self.expect_word("fi")?;
                return Ok(no);
            }
            self.expect_word("fi")?;
        }
        if self.peek()==Some(&Token::Punct('^')) { self.at+=1; }
        else { self.expect_word("return")?; }
        let value = self.parse_expr(0)?;
        self.expect_punct(';')?;
        Ok(value)
    }
    // Logical operators are guards only. Comparisons take scalar operands,
    // and conjunction binds more tightly than disjunction.
    fn parse_predicate(&mut self, min_bp: u8, depth: usize) -> Result<Predicate<Expr>, String> {
        if depth >= MAX_DEPTH { return Err("E_MINI_PARSE: predicate depth exceeded".into()); }
        let mut lhs = if self.starts_predicate_group() {
            self.at += 1;
            let group = self.parse_predicate(0, depth + 1)?;
            self.expect_punct(')')?;
            group
        } else {
            // Equality and ordered comparisons bind more tightly than integer
            // bitwise AND. A bitwise operand here must be parenthesized.
            let left = self.parse_expr(3)?;
            let cmp = match self.take()? {
                Token::EqEq => Compare::Eq,
                Token::NotEq => Compare::Ne,
                Token::LessEq => Compare::Le,
                Token::GreaterEq => Compare::Ge,
                Token::Word(w) if w == "eq" => Compare::Eq,
                Token::Punct('<') => Compare::Lt,
                Token::Punct('>') => Compare::Gt,
                _ => return Err("E_MINI_PARSE: expected comparison".into()),
            };
            Predicate::Compare(cmp, left, self.parse_expr(3)?)
        };
        loop {
            let (op, bp) = match self.peek() {
                Some(Token::AndAnd) => (Logic::And, 2),
                Some(Token::OrOr) => (Logic::Or, 1),
                _ => break,
            };
            if bp < min_bp { break; }
            self.at += 1;
            let rhs = self.parse_predicate(bp + 1, depth + 1)?;
            lhs = Predicate::Logic(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }
    // Parenthesized integer arithmetic is still parsed by parse_expr. A
    // comparison within the matching pair identifies a predicate group.
    fn starts_predicate_group(&self) -> bool {
        if self.peek() != Some(&Token::Punct('(')) { return false; }
        let mut nesting = 0;
        let mut comparison = false;
        for token in &self.tokens[self.at..] {
            match token {
                Token::Punct('(') => nesting += 1,
                Token::Punct(')') => {
                    nesting -= 1;
                    if nesting == 0 { return comparison; }
                }
                Token::EqEq | Token::NotEq | Token::LessEq | Token::GreaterEq |
                Token::Punct('<' | '>') | Token::AndAnd | Token::OrOr => comparison = true,
                Token::Word(word) if word == "eq" => comparison = true,
                _ => {}
            }
        }
        false
    }

    // Each write consumes one bounded SSA slot with no source-visible name.
    fn parse_view_write(&mut self) -> Result<(), String> {
        let Token::Word(name) = self.take()? else {
            return Err("E_MINI_PARSE: expected view".into());
        };
        let Some(Expr::Local(slot)) = self.resolve_name(&name) else {
            return Err("E_MINI_OWNERSHIP: expected local view".into());
        };
        self.expect_punct('.')?;
        self.expect_word("write")?;
        self.expect_punct('(')?;
        let initializer = self.parse_expr(0)?;
        self.expect_punct(')')?;
        self.expect_punct(';')?;
        if self.locals.len() >= MAX_LOCALS {
            return Err("E_MINI_PARSE: excessive local versions".into());
        }
        self.locals.push(LocalDecl {
            name: format!("$write{}", self.locals.len()), write_to: Some(slot),
            loan: None, transfer: false, initializer, is_const: true,
        });
        Ok(())
    }
    fn starts_local_decl(&self)->bool{matches!(self.peek(),Some(Token::Word(w)) if primitive(w)||matches!(w.as_str(),"const"|"val"|"let"|"Borrow"|"BorrowMut"))}
    fn parse_local_decl(&mut self)->Result<(),String>{
        // val and const both name a value that is never assigned again.
        let is_const=if matches!(self.peek(),Some(Token::Word(w)) if w=="const"||w=="val"){self.at+=1;true}else{false};
        let has_let = matches!(self.peek(), Some(Token::Word(w)) if w == "let");
        if has_let { self.at += 1; }
        let name_first = has_let && matches!(self.tokens.get(self.at+1), Some(Token::Punct(':')));
        use crate::ownership::AccessKind;
        let loan = match self.peek() {
            Some(Token::Word(w)) if !name_first && w == "Borrow" => Some(AccessKind::Shared),
            Some(Token::Word(w)) if !name_first && w == "BorrowMut" => Some(AccessKind::Mutable),
            _ => None,
        };
        if !name_first {
            if loan.is_some() {
                self.at += 1;
                self.expect_punct('<')?;
                self.expect_int()?;
                self.expect_punct('>')?;
            } else {
                self.expect_int()?;
            }
        }
        let name=match self.take()?{Token::Word(n)=>n,_=>return Err("E_MINI_PARSE: expected local name".into())};
        if name_first {
            self.expect_punct(':')?;
            self.expect_int()?;
        }
        self.check_binding(&name)?;
        if self.locals.len()>=MAX_LOCALS||self.params.contains(&name)||self.locals.iter().any(|l|l.name==name){return Err(format!("E_MINI_PARSE: duplicate or excessive local {name}"));}
        self.expect_punct('=')?;
        // This profile admits explicit transfers only as whole local initializers.
        let transfer=self.peek()==Some(&Token::Transfer);
        let initializer=if loan.is_some() || transfer || self.peek()==Some(&Token::CopyBang) {
            if loan.is_some() && self.peek()!=Some(&Token::BorrowBang) {
                return Err("E_MINI_PARSE: loan requires borrow!".into());
            }
            self.at+=1;
            if loan == Some(AccessKind::Mutable) {
                self.expect_word("mut")?;
            }
            let Token::Word(source)=self.take()? else {
                return Err("E_MINI_PARSE: expected local name".into());
            };
            let Some(Expr::Local(slot))=self.resolve_name(&source) else {
                return Err(format!("E_MINI_OWNERSHIP: expected an initialized local, got {source}"));
            };
            if self.locals[slot].loan.is_some() && (transfer || loan.is_some()) {
                return Err("E_MINI_OWNERSHIP: cannot transfer or reborrow a view".into());
            }
            Expr::Local(slot)
        } else { self.parse_expr(0)? };
        self.expect_punct(';')?;
        self.locals.push(LocalDecl{write_to:None,loan,transfer,name,initializer,is_const});Ok(())
    }
    fn resolve_name(&self,name:&str)->Option<Expr>{
        self.locals.iter().position(|l|l.name==name).map(Expr::Local)
            .or_else(||self.params.iter().position(|p|p==name).map(Expr::Param))
    }
    fn parse_expr(&mut self,min_bp:u8)->Result<Expr,String>{
        self.depth+=1;if self.depth>MAX_DEPTH{self.depth-=1;return Err("E_MINI_PARSE: expression depth exceeded".into());}
        let parsed=(||{
            let mut lhs=self.parse_primary()?;
            loop {
                let (op, bp) = match self.peek() {
                    Some(Token::Punct('&')) => (Op::BitAnd, 2),
                    Some(Token::ShiftLeft) => (Op::ShiftLeft, 5),
                    Some(Token::ShiftRight) => (Op::ShiftRight, 5),
                    Some(Token::Punct('+')) => (Op::Add, 10),
                    Some(Token::Punct('-')) => (Op::Sub, 10),
                    Some(Token::Punct('*')) => (Op::Mul, 20),
                    Some(Token::Punct('/')) => (Op::Div, 20),
                    _ => break,
                };
                if bp<min_bp{break;}self.at+=1;let rhs=self.parse_expr(bp+1)?;
                lhs=Expr::Binary(op,Box::new(lhs),Box::new(rhs));
            }Ok(lhs)
        })();
        self.depth-=1;parsed
    }
    fn parse_primary(&mut self)->Result<Expr,String>{
        match self.take()?{
            Token::Number(s)=>Ok(Expr::Literal(parse_positive(&s)?)),
            Token::Word(mut name)=>{
                if let Some(import) = &self.import {
                    let unit = import.unit;
                    let kind = import.kind;
                    if import.binding == name {
                        name = if kind == ImportKind::Function {
                            unit.name.into()
                        } else {
                            self.expect_punct('.')?;
                            let Token::Word(member) = self.take()? else {
                                return Err("E_MINI_IMPORT: expected registered member".into());
                            };
                            if !unit.exports.iter().any(|(export, _)| *export == member) {
                                return Err("E_MINI_IMPORT: unregistered library member".into());
                            }
                            member
                        };
                        if self.peek() != Some(&Token::Punct('(')) {
                            return Err("E_MINI_IMPORT: expected direct function call".into());
                        }
                    } else if unit.exports.iter().any(|(export, _)| *export == name)
                        && self.peek() == Some(&Token::Punct('(')) {
                        return Err("E_MINI_IMPORT: library member not bound by this import".into());
                    }
                }
                if matches!(self.peek(),Some(Token::Punct('('))){
                    self.at+=1;let mut args=Vec::new();
                    if !matches!(self.peek(),Some(Token::Punct(')'))){
                        loop{args.push(self.parse_expr(0)?);match self.peek(){Some(Token::Punct(','))=>self.at+=1,Some(Token::Punct(')'))=>break,_=>return Err("E_MINI_PARSE: expected call comma or )".into())}}
                    }
                    self.expect_punct(')')?;Ok(Expr::Call(name,args))
                }else{
                    if self.locals.iter().any(|l| l.name == name && l.loan.is_some()) {
                        return Err("E_MINI_OWNERSHIP: use copy! to read a scalar view".into());
                    }
                    self.resolve_name(&name).ok_or_else(||format!("E_MINI_PARSE: unknown identifier {name}"))
                }
            }
            Token::Punct('-')=>{
                if let Some(Token::Number(s))=self.peek(){
                    let mag=parse_magnitude(s)?;self.at+=1;
                    if mag==1_u64<<63{return Ok(Expr::Literal(i64::MIN));}
                    if mag<=i64::MAX as u64{return Ok(Expr::Literal(-(mag as i64)));}
                    return Err("E_MINI_PARSE: integer literal out of range".into());
                }
                if self.depth>=MAX_DEPTH{return Err("E_MINI_PARSE: expression depth exceeded".into());}
                self.depth+=1;let inner=self.parse_primary();self.depth-=1;Ok(Expr::Neg(Box::new(inner?)))
            }
            Token::Punct('(')=>{let e=self.parse_expr(0)?;self.expect_punct(')')?;Ok(e)}
            _=>Err("E_MINI_PARSE: expected integer expression".into())
        }
    }
}
fn parse_magnitude(s:&str)->Result<u64,String>{
    let b=s.as_bytes();
    if b.is_empty()||b[0]==b'_'||b[b.len()-1]==b'_'||b.windows(2).any(|w|w==b"__")||
       b.iter().enumerate().any(|(i,x)|*x==b'_'&&(i==0||i+1==b.len()||!b[i-1].is_ascii_digit()||!b[i+1].is_ascii_digit())){
        return Err("E_MINI_PARSE: invalid integer separator".into());
    }
    s.replace('_',"").parse::<u64>().map_err(|_|"E_MINI_PARSE: integer literal out of range".into())
}
fn parse_positive(s:&str)->Result<i64,String>{i64::try_from(parse_magnitude(s)?).map_err(|_|"E_MINI_PARSE: positive integer out of range".into())}
/// Turns the members of file-local modules into plain functions.
fn flatten_modules(tokens: Vec<Token>) -> Result<Vec<Token>, String> {
    use crate::module_names::{flatten, Piece};
    let pieces: Vec<_> = tokens.iter().map(|token| match token {
        Token::Word(word) => Piece::Word(word),
        Token::Punct(value) => Piece::Punct(*value as u8),
        _ => Piece::Other,
    }).collect();
    let edits = flatten(&pieces, reserved).map_err(|code| format!("{code}: invalid module or module call"))?;
    let mut out = Vec::with_capacity(tokens.len());
    let mut kept = 0;
    for edit in edits {
        out.extend_from_slice(&tokens[kept..edit.tokens.start]);
        out.extend(edit.name.map(Token::Word));
        kept = edit.tokens.end;
    }
    out.extend_from_slice(&tokens[kept..]);
    Ok(out)
}
/// Primitive type names that resolve without an import (atto-spec
/// automatic-prelude-v1). `i64` and `int64` are already `int` here.
fn primitive(name: &str) -> bool {
    matches!(name,"int"|"i64"|"int64"|"i8"|"int8"|"i16"|"int16"|"i32"|"int32"|"uint"|"u64"|"uint64"
        |"u8"|"uint8"|"u16"|"uint16"|"u32"|"uint32"|"bool"|"boolean")
}
/// Words that cannot name a module or an imported binding.
fn reserved(name: &str) -> bool {
    primitive(name) || matches!(name,"return"|"if"|"else"|"fi"|"then"|"do"|"let"|"const"|"fnc"|"import"|"as"|"from"|"pub"|"namespace"|"module"|"ns"|"main")
}
pub fn parse_program(source:&str)->Result<Program,String>{
    let mut parser = Parser::new(source)?;
    if matches!(parser.peek(), Some(Token::Word(w)) if w == "import") {
        parser.registered_import()?;
    }
    let tokens = parser.tokens.split_off(parser.at);
    if let Some(import) = &parser.import {
        for (i, token) in tokens.iter().enumerate() {
            if !matches!(token, Token::Word(w) if w == "define") { continue; }
            let module = i + 1 + usize::from(matches!(tokens.get(i + 1), Some(Token::Word(w)) if w == "pub"));
            if matches!(tokens.get(module), Some(Token::Word(w)) if w == "module")
                && matches!(tokens.get(module + 1), Some(Token::Word(w)) if w == &import.binding) {
                return Err("E_MINI_IMPORT: imported binding collision".into());
            }
        }
    }
    parser.tokens = flatten_modules(tokens)?;
    parser.at = 0;
    parser.parse_program()
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test] fn parses_multiple_pure_functions_and_calls(){
  let p=parse_program("pub fnc inc(x: int): int { return x + 1; } pub fnc main(): int { return inc(41); }").unwrap();
  assert_eq!(p.functions.len(),2);assert_eq!(p.entry,1);
  assert!(matches!(p.functions[1].result,Expr::Call(ref n,_) if n=="inc"));
 }
 #[test] fn rejects_duplicate_and_malformed_functions(){
  assert!(parse_program("fnc main(): int { return 0; } fnc main(): int { return 1; }").is_err());
  assert!(parse_program("fnc helper(x: bool): int { return 1; } fnc main(): int { return 0; }").is_err());
  assert!(parse_program("fnc main(): int { return unknown(1); }").is_ok()); // name is validated in typed HIR
 }
 #[test] fn resolves_only_the_pinned_identity_import(){
  let p=parse_program("import fnc identity from core.identity; pub fnc main(): int { return identity(42); }").unwrap();
  assert_eq!(p.functions.len(),2);assert_eq!(p.entry,1);
  assert_eq!(p.functions[0].name,"identity");
  assert!(matches!(p.functions[0].result,Expr::Param(0)));
  assert!(matches!(p.functions[1].result,Expr::Call(ref n,_) if n=="identity"));
  for bad in [
   "import fnc identity from core.deploy_route; fnc main():int{return 0;}",
   "import fnc identity from std.identity; fnc main():int{return 0;}",
   "import fnc identity from core.identity; import fnc identity from core.identity; fnc main():int{return 0;}",
   "import fnc identity from core.identity; fnc identity(x:int):int{return x+1;} fnc main():int{return 0;}",
   "import fnc identity from core.identity; fnc main(identity:int):int{return identity;}",
  ]{assert!(parse_program(bad).is_err(),"{bad}");}
 }
 #[test] fn statement_else_do_is_scoped_to_its_guard() {
  for body in [
   "if a eq 0 do return 0; elif a == 1 do return 1; else do return a; fi",
   "if a eq 0 do return 0; else do\nif a > 1 do return 2; fi return 1; fi",
   "if a eq 0 do return 0; else return a; fi",
  ] {
   parse_program(&format!("fnc main(int a):int{{{body}}}")).unwrap();
  }
  for body in [
   "if a eq 0 then return 0; else do return a; fi",
   "if a eq 0 do return 0; elif a == 1 then return 1; else do return a; fi",
   "if a eq 0 do return 0; else\ndo return a; fi",
   "if a eq 0 do return 0; else do do return a; fi",
   "if a eq 0 do return 0; else do if a > 1 do return 2; fi return 1; fi",
  ] {
   assert!(parse_program(&format!("fnc main(int a):int{{{body}}}")).is_err(),"{body}");
  }
 }
 #[test] fn parses_compound_scalar_guards_and_typed_let() {
  let p=parse_program("fnc main(int a,int b,int c):int{let x:int=a; if x eq 0 || b >= 0 && (c+1) != 2 do return 42; fi return 7;}").unwrap();
  let Guard::Test(Predicate::Logic(Logic::Or,_,right))=&p.functions[0].guards[0] else {panic!("expected disjunction")};
  assert!(matches!(**right,Predicate::Logic(Logic::And,_,_)));
  let p=parse_program("fnc main(int a,int b,int c):int{if (a eq 0 || b <= 0) && c > 1 then return 42; fi return 7;}").unwrap();
  let Guard::Test(Predicate::Logic(Logic::And,left,_))=&p.functions[0].guards[0] else {panic!("expected conjunction")};
  assert!(matches!(**left,Predicate::Logic(Logic::Or,_,_)));
  for body in ["if a eq 0 || b then return 1; fi return 0;", "if a eq 0 && then return 1; fi return 0;", "let x:bool=a; return x;", "return a eq b;"] {
   assert!(parse_program(&format!("fnc main(int a,int b):int{{{body}}}")).is_err(),"{body}");
  }
 }
 #[test] fn html_width_module_binds_only_the_registered_exports() {
  let import="import module html_text_width_v1 as widths from core.html_text_width_v1;";
  let p=parse_program(&format!("{import} fnc main():int{{return widths.checked_step(36,42,34);}}")).unwrap();
  assert_eq!(p.functions.len(),3);
  assert_eq!(p.functions[0].name,"octet_width");
  assert_eq!(p.functions[1].name,"checked_step");
  for call in ["octet_width(60)","widths.missing(60)","html_text_width_v1.octet_width(60)"] {
   assert!(parse_program(&format!("{import} fnc main():int{{return {call};}}")).is_err(),"{call}");
  }
 }
 #[test] fn registered_capacity_and_endian_imports_keep_the_entry_arity() {
  let capacity="import module budget_growth_v2 as growth from core.budget_growth_v2;";
  let p=parse_program(&format!("{capacity} fnc main(int a,int b,int c,int d):int{{return growth.plan(a,b,c,d,d);}}")).unwrap();
  assert_eq!(p.functions[0].params.len(),5);
  assert!(crate::hir::lower(&p).is_ok());
  for bad in [
   "fnc main(int a,int b,int c,int d,int e):int{return e;}",
   "fnc helper(int a,int b,int c,int d,int e,int f):int{return f;} fnc main():int{return 0;}",
   "import fnc u32_endian from core.u32_endian; fnc main():int{return 0;}",
   "import ns u32_endian as bytes from core.u32_endian; fnc main():int{return u32_low8(1);}",
  ] {assert!(parse_program(bad).is_err(),"{bad}");}
  let wrong=parse_program(&format!("{capacity} fnc main():int{{return growth.plan(1,2,3,4);}}")).unwrap();
  assert!(crate::hir::lower(&wrong).is_err());
  let p=parse_program("import ns u32_endian as bytes from core.u32_endian; fnc main():int{return bytes.u32_pack_le(1,2,3,4);}").unwrap();
  assert_eq!(p.functions.len(),7);
  assert!(crate::hir::lower(&p).is_ok());
 }
 #[test] fn preserves_local_rules(){
  assert!(parse_program("pub fnc main(): int { int x = 1; return x; }").is_ok());
  assert!(parse_program("pub fnc main(): int { int x = y; int y = 2; return x; }").is_err());
  assert!(parse_program("define actor A as end").is_err());
 }
}

#[cfg(test)]
mod import_tests {
    use super::*;

    #[test]
    fn reserved_imports_cannot_be_shadowed_inside_branches() {
        for body in [
            "if 0 eq 1 then int identity=0; ^ identity; fi ^ 42;",
            "if 0 eq 1 then ^ 42; else const int identity=0; ^ 1; fi",
        ] {
            let source=format!("import fnc identity from core.identity; fnc main():int{{{body}}}");
            assert!(parse_program(&source).unwrap_err().contains("binding collision"));
        }
    }

    #[test]
    fn alias_does_not_create_a_second_binding() {
        for bad in [
            "import fnc identity as id from core.identity; fnc main():int{^ identity(42);}",
            "import ns identity from core.identity; fnc main():int{^ identity(42);}",
            "import ns identity as id from core.identity; fnc main():int{^ id.other(42);}",
            "import ns identity as id from core.identity; fnc main(int id):int{^ 1;}",
            "import fnc identity from 'core.identity.extra'; fnc main():int{^ 1;}",
            "import fnc identity from pkg 'core.identity'; fnc main():int{^ 1;}",
            "import fnc identity from 'core/../identity'; fnc main():int{^ 1;}",
        ] {
            assert!(parse_program(bad).is_err(),"{bad}");
        }
    }
}

#[cfg(test)]
mod module_tests {
    use super::*;

    /// The interpreted result, through the typed call graph.
    fn run(source: &str) -> i64 {
        use crate::hir::{BinaryOp, Expr, ExprKind, Program};
        fn eval(p: &Program, e: &Expr, args: &[i64]) -> i64 {
            match &e.kind {
                ExprKind::Literal(n) => *n,
                ExprKind::Parameter(i) => args[*i],
                ExprKind::Call(f, xs) => {
                    let xs: Vec<_> = xs.iter().map(|x| eval(p, x, args)).collect();
                    eval(p, &p.functions[*f].result, &xs)
                }
                ExprKind::Neg(x) => -eval(p, x, args),
                ExprKind::Binary(op, a, b) => {
                    let (a, b) = (eval(p, a, args), eval(p, b, args));
                    match op { BinaryOp::Add => a + b, BinaryOp::Sub => a - b, BinaryOp::Mul => a * b, BinaryOp::Div => a / b, BinaryOp::BitAnd => a & b, BinaryOp::ShiftLeft => ((a as u64) << b) as i64, BinaryOp::ShiftRight => ((a as u64) >> b) as i64 }
                }
                ExprKind::Local(_) => unreachable!("these programs have no locals"),
            }
        }
        let program = parse_program(source).and_then(|ast| crate::hir::lower(&ast)).unwrap_or_else(|e| panic!("{source}: {e}"));
        eval(&program, &program.functions[program.entry].result, &[])
    }
    fn rejected(source: &str, code: &str) {
        let error = parse_program(source).unwrap_err();
        assert!(error.starts_with(code), "{source}: {error}");
    }

    #[test]
    fn registered_probe_ids_preserve_the_module_and_its_exports() {
        assert_eq!(run("import module PerfIds from core.perf_ids;
            pub fnc main():int { return PerfIds.future_waiter_notify() + PerfIds.map_set() + PerfIds.map_get_optional() + PerfIds.map_delete() - 68; }"), 42);
        for selector in ["core.perf_ids", "'core.perf_ids'", "\"core.perf_ids\""] {
            assert_eq!(run(&format!("import module PerfIds as probes from {selector};
                pub fnc main():int {{ return probes.map_set()+15; }}")), 42);
        }
        for bad in [
            "import module PerfIds as probes from core.perf_ids; fnc main():int{return map_set();}",
            "import module PerfIds as probes from core.perf_ids; fnc main():int{return PerfIds.map_set();}",
            "import module PerfIds as probes from core.perf_ids; fnc main():int{return probes.actor_user_mail_queue();}",
            "import module PerfIds as probes from core.perf_ids; define module probes as pub fnc map_set():int{return 0;} end fnc main():int{return probes.map_set();}",
            "import fnc map_set from core.perf_ids; fnc main():int{return map_set();}",
            "import module PerfIds from actor.perf_ids; fnc main():int{return 0;}",
        ] {
            assert!(parse_program(bad).is_err(), "{bad}");
        }
        let bad_arity = parse_program("import module PerfIds from core.perf_ids; fnc main():int{return PerfIds.map_set(1);}").unwrap();
        assert!(crate::hir::lower(&bad_arity).is_err());
    }

    #[test]
    fn both_body_forms_run_for_plain_and_dotted_names() {
        for name in ["foo", "foo.bar", "foo.bar.baz", "a.b.c.d.e.f.g.h"] {
            for (open, close) in [("as", "end"), ("{", "}")] {
                for define in ["define module", "define pub module"] {
                    assert_eq!(run(&format!("{define} {name} {open}
                        fnc one(): int {{ return 1; }}
                        pub fnc next(int n): int {{ return n + one() + {name}.one(); }}
                        {close} pub fnc main(): int {{ return {name}.next(40); }}")), 42);
                }
            }
        }
    }

    #[test]
    fn a_dotted_name_is_one_flat_name() {
        assert_eq!(run("define module foo { pub fnc f(): int { return 1; } }
            define module foo.bar { pub fnc f(): int { return 10; } pub fnc baz(): int { return 100; } }
            pub fnc main(): int { return foo.f() + foo.bar.f() + foo.bar.baz() + foo.bar.baz.f() + foo_bar.f(); }
            define module foo.bar.baz as pub fnc f(): int { return 1000; } end
            define module foo_bar { pub fnc f(): int { return 10000; } }"), 11111);
    }

    #[test]
    fn modules_work_next_to_the_registered_import() {
        assert_eq!(run("import ns identity as id from core.identity;
            define module a.b { fnc identity(int x): int { return x + 1; } pub fnc f(int x): int { return a.b.identity(id.identity(x)); } }
            pub fnc main(): int { return a.b.f(41); }"), 42);
    }

    #[test]
    fn a_path_and_a_local_with_the_same_first_name_are_ambiguous() {
        let module = "define module foo.bar { pub fnc f(): int { return 42; } }";
        for body in ["fnc g(int foo): int { return foo.bar.f(); } fnc main(): int { return g(1); }",
                     "fnc main(): int { int foo = 1; return foo.bar.f() + foo; }"] {
            rejected(&format!("{module} {body}"), "E_MODULE_PATH_AMBIGUOUS");
        }
        assert_eq!(run(&format!("{module} fnc g(int foo): int {{ return foo; }} fnc main(): int {{ return foo.bar.f() + g(0); }}")), 42);
    }

    #[test]
    fn malformed_modules_and_private_calls_are_rejected() {
        let (f, main) = ("pub fnc f(): int { return 1; }", "pub fnc main(): int { return 42; }");
        for (source, code) in [
            (format!("define module a.b.c.d.e.f.g.h.i {{ {f} }} {main}"), "E_SOURCE_LIMIT"),
            (format!("define module a.b {{ {f} }} define module a.b as end {main}"), "E_DUPLICATE"),
            (format!("define module a.b {{ {f} {f} }} {main}"), "E_DUPLICATE"),
            (format!("define module a.b as {f} }} {main}"), "E_SYNTAX"),
            (format!("define module a.b {{ {f} end {main}"), "E_SYNTAX"),
            (format!("define module a.b as {{ {f} }} end {main}"), "E_SYNTAX"),
            (format!("define module a. {{ {f} }} {main}"), "E_SYNTAX"),
            (format!("define module a.if {{ {f} }} {main}"), "E_RESERVED"),
            (format!("define module class {{ {f} }} {main}"), "E_RESERVED"),
            (format!("define module match.a {{ {f} }} {main}"), "E_RESERVED"),
            (format!("define module a.unless {{ {f} }} {main}"), "E_RESERVED"),
            ("define module a.b { fnc f(): int { return 1; } } fnc main(): int { return a.b.f(); }".into(), "E_PRIVATE"),
            (format!("define module a.b {{ {f} }} fnc main(): int {{ return a.b.g(); }}"), "E_UNBOUND"),
        ] {
            rejected(&source, code);
        }
    }
}

#[cfg(test)]
mod primitive_name_tests {
    use super::*;

    #[test]
    fn int_i64_and_int64_are_one_type() {
        let template = "fnc f(@ a, b: @): @ { return a + b; } pub fnc main() -> @ {
            @ x = 40; const @ y = 2; Borrow<@> v = borrow! x; @ z = copy! v; return f(z, y); }";
        let want = parse_program(&template.replace('@', "int")).unwrap();
        for name in ["i64", "int64"] {
            assert_eq!(parse_program(&template.replace('@', name)).unwrap(), want, "{name}");
        }
        let mixed = "fnc f(i64 a, b: int64): int { return a + b; } pub fnc main() -> int64 {
            int x = 40; const i64 y = 2; Borrow<int64> v = borrow! x; i64 z = copy! v; return f(z, y); }";
        assert_eq!(parse_program(mixed).unwrap(), want);
    }

    #[test]
    fn other_widths_are_refused_by_name() {
        for name in ["i8", "int8", "i16", "int16", "i32", "int32", "u8", "uint8", "u16", "uint16",
                     "u32", "uint32", "u64", "uint", "uint64", "bool", "boolean"] {
            for template in [
                "pub fnc main(): @ { return 1; }",
                "pub fnc main(@ x): int { return 1; }",
                "pub fnc main(x: @): int { return 1; }",
                "pub fnc main(): int { @ x = 1; return x; }",
                "pub fnc main(): int { const @ x = 1; return x; }",
                "pub fnc main(): int { int y = 1; Borrow<@> x = borrow! y; return y; }",
                "pub fnc main(): int { if 1 eq 1 then @ x = 1; ^ x; fi ^ 2; }",
            ] {
                let source = template.replace('@', name);
                assert_eq!(parse_program(&source).unwrap_err(), format!("E_MINI_TYPE: unsupported primitive type {name}"), "{source}");
            }
        }
        // Case matters, and primitives take no type arguments.
        for name in ["Int64", "INT", "int64<int>"] {
            assert!(parse_program(&format!("pub fnc main(): {name} {{ return 1; }}")).is_err(), "{name}");
        }
    }

    #[test]
    fn primitive_names_cannot_be_bound() {
        for name in ["int", "i64", "int64", "i32", "int32", "u8", "uint", "bool", "boolean"] {
            for template in [
                "fnc @(): int { return 1; } pub fnc main(): int { return 2; }",
                "pub fnc main(int @): int { return 1; }",
                "pub fnc main(@: int): int { return 1; }",
                "pub fnc main(): int { int @ = 1; return 1; }",
                "import fnc identity as @ from core.identity; pub fnc main(): int { return 1; }",
                "define module @ { pub fnc f(): int { return 1; } } pub fnc main(): int { return 1; }",
            ] {
                let source = template.replace('@', name);
                assert!(parse_program(&source).is_err(), "{source}");
            }
        }
    }
}
