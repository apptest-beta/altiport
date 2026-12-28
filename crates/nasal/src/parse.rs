//! Lexer and parser for Nasal, the script language FlightGear aircraft are written in.
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok { Num(f64), Str(Rc<str>), Id(Rc<str>), Op(&'static str), Eof }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bin { Add, Sub, Mul, Div, Cat, Eq, Ne, Lt, Le, Gt, Ge, And, Or, Coalesce, BitAnd, BitOr, BitXor }

#[derive(Debug)]
pub struct FuncDef { pub params: Vec<(Rc<str>, Option<Expr>)>, pub rest: Option<Rc<str>>, pub body: Vec<Expr>, pub file: Rc<str>, pub line: u32 }

#[derive(Debug)]
pub enum Expr {
    Nil, Num(f64), Str(Rc<str>), Id(Rc<str>, u32),
    Vector(Vec<Expr>), Hash(Vec<(Rc<str>, Expr)>), Func(Rc<FuncDef>),
    Neg(Box<Expr>), Not(Box<Expr>), BitNot(Box<Expr>), Bin(Bin, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Var(Box<Expr>), Tuple(Vec<Expr>),
    Assign(Option<Bin>, Box<Expr>, Box<Expr>),
    Member(Box<Expr>, Rc<str>, u32), Index(Box<Expr>, Box<Expr>, u32), Slice(Box<Expr>, Vec<SliceItem>),
    Call(Box<Expr>, Vec<Expr>, u32), CallNamed(Box<Expr>, Vec<(Rc<str>, Expr)>, u32),
    If(Vec<(Expr, Vec<Expr>)>, Option<Vec<Expr>>),
    While(Box<Expr>, Vec<Expr>), For(Box<[Expr; 3]>, Vec<Expr>), Foreach { index: bool, var: Box<Expr>, list: Box<Expr>, body: Vec<Expr> },
    Return(Option<Box<Expr>>), Break, Continue,
}
#[derive(Debug)]
pub enum SliceItem { One(Expr), Range(Option<Expr>, Option<Expr>) }

const OPS: &[&str] = &["...", "+=", "-=", "*=", "/=", "~=", "|=", "&=", "^=", "==", "!=", "<=", ">=", "??", "?.", "?[", "(", ")", "[", "]", "{", "}", ",", ";", ":", ".", "=", "+", "-", "*", "/", "~", "<", ">", "!", "?", "|", "&", "^"];

pub fn lex(src: &str) -> Result<Vec<(Tok, u32)>, String> {
    let b = src.as_bytes(); let mut i = 0; let mut line = 1; let mut out = vec![];
    'outer: while i < b.len() {
        let ch = b[i];
        if ch == b'\n' { line += 1; i += 1; continue }
        if ch.is_ascii_whitespace() || ch >= 0x80 { i += 1; continue }
        if ch == b'#' { while i < b.len() && b[i] != b'\n' { i += 1 } continue }
        if ch.is_ascii_digit() || (ch == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
            if ch == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X')) {
                let s = i + 2; i = s; while i < b.len() && b[i].is_ascii_hexdigit() { i += 1 }
                out.push((Tok::Num(i64::from_str_radix(&src[s..i], 16).map_err(|e| format!("line {line}: {e}"))? as f64), line)); continue
            }
            let s = i; while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') { i += 1 }
            if i < b.len() && (b[i] | 32) == b'e' {
                let mut j = i + 1; if matches!(b.get(j), Some(b'+' | b'-')) { j += 1 }
                if b.get(j).is_some_and(u8::is_ascii_digit) { while j < b.len() && b[j].is_ascii_digit() { j += 1 } i = j }
            }
            out.push((Tok::Num(src[s..i].parse().map_err(|_| format!("line {line}: bad number {}", &src[s..i]))?), line)); continue
        }
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let s = i; while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1 }
            out.push((Tok::Id(src[s..i].into()), line)); continue
        }
        if matches!(ch, b'"' | b'\'' | b'`') {
            let start = line; let mut s: Vec<u8> = vec![]; i += 1;
            loop {
                let Some(&c) = b.get(i) else { return Err(format!("line {start}: string never ends")) };
                if c == ch { i += 1; break }
                if c == b'\n' { line += 1 }
                if c == b'\\' && i + 1 < b.len() {
                    let n = b[i + 1]; i += 2;
                    if ch == b'"' { match n { b'n' => s.push(b'\n'), b't' => s.push(b'\t'), b'r' => s.push(b'\r'), b'x' => { let v = src.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(b'?'); s.push(v); i += 2 } _ => s.push(n) } }
                    else { if n != ch && n != b'\\' { s.push(b'\\') } s.push(n) }
                    continue
                }
                s.push(c); i += 1;
            }
            let s = String::from_utf8_lossy(&s);
            // Backquotes are a character code, not a string.
            if ch == b'`' { out.push((Tok::Num(s.chars().next().map_or(0.0, |c| c as u32 as f64)), start)) } else { out.push((Tok::Str(s.as_ref().into()), start)) }
            continue
        }
        for op in OPS { if src[i..].starts_with(op) { out.push((Tok::Op(op), line)); i += op.len(); continue 'outer } }
        return Err(format!("line {line}: unexpected character {:?}", ch as char));
    }
    out.push((Tok::Eof, line)); Ok(out)
}

pub struct Parser { t: Vec<(Tok, u32)>, p: usize, file: Rc<str> }
type R<T> = Result<T, String>;
impl Parser {
    pub fn parse(src: &str, file: &str) -> R<Vec<Expr>> {
        let t = lex(src).map_err(|e| format!("{file}: {e}"))?; let mut p = Self { t, p: 0, file: file.into() }; let body = p.block_until(None)?; Ok(body)
    }
    fn peek(&self) -> &Tok { &self.t[self.p].0 }
    fn line(&self) -> u32 { self.t[self.p].1 }
    fn next(&mut self) -> Tok { let t = self.t[self.p].0.clone(); if self.p + 1 < self.t.len() { self.p += 1 } t }
    fn is(&self, op: &str) -> bool { matches!(self.peek(), Tok::Op(o) if *o == op) }
    fn kw(&self, k: &str) -> bool { matches!(self.peek(), Tok::Id(o) if &**o == k) }
    fn eat(&mut self, op: &str) -> bool { let y = self.is(op); if y { self.next(); } y }
    fn eat_kw(&mut self, k: &str) -> bool { let y = self.kw(k); if y { self.next(); } y }
    fn err<T>(&self, m: String) -> R<T> { Err(format!("{}:{}: {m}", self.file, self.line())) }
    fn need(&mut self, op: &str) -> R<()> { if self.eat(op) { Ok(()) } else { self.err(format!("expected '{op}', found {:?}", self.peek())) } }
    fn ident(&mut self) -> R<Rc<str>> { match self.next() { Tok::Id(s) => Ok(s), t => self.err(format!("expected a name, found {t:?}")) } }

    fn block_until(&mut self, end: Option<&str>) -> R<Vec<Expr>> {
        let mut out = vec![];
        loop {
            while self.eat(";") {}
            match end { Some(e) if self.eat(e) => return Ok(out), None if *self.peek() == Tok::Eof => return Ok(out), _ => {} }
            if *self.peek() == Tok::Eof { return self.err("file ended inside a block".into()) }
            let (e, closed) = self.statement()?; out.push(e);
            // A statement that ends in '}' needs no semicolon; anything else needs one or the end of the block.
            if closed || self.is(";") || end.is_some_and(|e| self.is(e)) || *self.peek() == Tok::Eof { continue }
            if matches!(self.t[self.p - 1].0, Tok::Op("}")) { continue }
            return self.err(format!("expected ';', found {:?}", self.peek()));
        }
    }
    fn block(&mut self) -> R<Vec<Expr>> { if self.eat("{") { self.block_until(Some("}")) } else { let (e, closed) = self.statement()?; if !closed { self.eat(";"); } Ok(vec![e]) } }
    fn statement(&mut self) -> R<(Expr, bool)> {
        let Tok::Id(k) = self.peek().clone() else { return Ok((self.expr()?, false)) };
        Ok(match &*k {
            "if" => {
                self.next(); let mut arms = vec![]; let mut other = None;
                self.need("(")?; let c = self.expr()?; self.need(")")?; arms.push((c, self.block()?));
                loop {
                    if self.eat_kw("elsif") || (self.kw("else") && matches!(&self.t[self.p + 1].0, Tok::Id(s) if &**s == "if") && { self.next(); self.next(); true }) {
                        self.need("(")?; let c = self.expr()?; self.need(")")?; arms.push((c, self.block()?));
                    } else if self.eat_kw("else") { other = Some(self.block()?); break } else { break }
                }
                (Expr::If(arms, other), true)
            }
            "while" => { self.next(); self.need("(")?; let c = self.expr()?; self.need(")")?; (Expr::While(Box::new(c), self.block()?), true) }
            "for" => {
                self.next(); self.need("(")?; let part = |s: &mut Self, end: &str, empty: Expr| -> R<Expr> { if s.eat(end) { return Ok(empty) } let e = s.expr()?; s.need(end)?; Ok(e) };
                let a = part(self, ";", Expr::Nil)?; let b = part(self, ";", Expr::Num(1.0))?; let c = part(self, ")", Expr::Nil)?; (Expr::For(Box::new([a, b, c]), self.block()?), true)
            }
            "foreach" | "forindex" => {
                self.next(); self.need("(")?; let var = self.expr()?; self.need(";")?; let list = self.expr()?; self.need(")")?;
                (Expr::Foreach { index: &*k == "forindex", var: Box::new(var), list: Box::new(list), body: self.block()? }, true)
            }
            _ => (self.expr()?, false),
        })
    }
    fn expr(&mut self) -> R<Expr> {
        let l = self.cond()?;
        let op = match self.peek() { Tok::Op("=") => None, Tok::Op("+=") => Some(Bin::Add), Tok::Op("-=") => Some(Bin::Sub), Tok::Op("*=") => Some(Bin::Mul), Tok::Op("/=") => Some(Bin::Div), Tok::Op("~=") => Some(Bin::Cat), Tok::Op("|=") => Some(Bin::BitOr), Tok::Op("&=") => Some(Bin::BitAnd), Tok::Op("^=") => Some(Bin::BitXor), _ => return Ok(l) };
        self.next(); Ok(Expr::Assign(op, Box::new(l), Box::new(self.expr()?)))
    }
    fn cond(&mut self) -> R<Expr> {
        let c = self.binary(0)?; if !self.eat("?") { return Ok(c) }
        let a = self.expr()?; self.need(":")?; let b = self.expr()?; Ok(Expr::Cond(Box::new(c), Box::new(a), Box::new(b)))
    }
    fn binop(&self) -> Option<(Bin, u8)> {
        Some(match self.peek() {
            Tok::Id(s) => match &**s { "or" => (Bin::Or, 1), "and" => (Bin::And, 2), _ => return None },
            Tok::Op(o) => match *o { "??" => (Bin::Coalesce, 0), "|" => (Bin::BitOr, 3), "^" => (Bin::BitXor, 3), "&" => (Bin::BitAnd, 4), "==" => (Bin::Eq, 5), "!=" => (Bin::Ne, 5), "<" => (Bin::Lt, 6), "<=" => (Bin::Le, 6), ">" => (Bin::Gt, 6), ">=" => (Bin::Ge, 6), "+" => (Bin::Add, 7), "-" => (Bin::Sub, 7), "~" => (Bin::Cat, 7), "*" => (Bin::Mul, 8), "/" => (Bin::Div, 8), _ => return None },
            _ => return None,
        })
    }
    fn binary(&mut self, min: u8) -> R<Expr> {
        let mut l = self.unary()?;
        while let Some((op, p)) = self.binop() { if p < min { break } self.next(); let r = self.binary(p + 1)?; l = Expr::Bin(op, Box::new(l), Box::new(r)) }
        Ok(l)
    }
    fn unary(&mut self) -> R<Expr> {
        if self.eat("-") { return Ok(Expr::Neg(Box::new(self.unary()?))) } if self.eat("!") { return Ok(Expr::Not(Box::new(self.unary()?))) }
        if self.eat("+") { return self.unary() } if self.eat("~") { return Ok(Expr::BitNot(Box::new(self.unary()?))) }
        if self.eat_kw("var") { return Ok(Expr::Var(Box::new(self.primary()?))) }
        let mut e = self.primary()?;
        loop {
            let line = self.line();
            if self.eat(".") || self.eat("?.") { let n = self.ident()?; e = Expr::Member(Box::new(e), n, line) }
            else if self.eat("(") {
                if self.eat(")") { e = Expr::Call(Box::new(e), vec![], line); continue }
                let named = matches!((self.peek(), &self.t[self.p + 1].0), (Tok::Id(_), Tok::Op(":")));
                if named { let mut a = vec![]; loop { if self.eat(")") { break } let k = self.ident()?; self.need(":")?; a.push((k, self.expr()?)); if !self.eat(",") { self.need(")")?; break } } e = Expr::CallNamed(Box::new(e), a, line) }
                else { let mut a = vec![]; loop { if self.eat(")") { break } a.push(if self.is(",") { Expr::Nil } else { self.expr()? }); if !self.eat(",") { self.need(")")?; break } } e = Expr::Call(Box::new(e), a, line) }
            } else if self.eat("[") {
                let mut items = vec![]; let mut plain = true;
                loop {
                    let a = if self.is(":") { None } else { Some(self.expr()?) };
                    if self.eat(":") { plain = false; let b = if self.is("]") || self.is(",") { None } else { Some(self.expr()?) }; items.push(SliceItem::Range(a, b)) } else { items.push(SliceItem::One(a.unwrap())) }
                    if !self.eat(",") { self.need("]")?; break }
                }
                e = if plain && items.len() == 1 { let Some(SliceItem::One(i)) = items.pop() else { unreachable!() }; Expr::Index(Box::new(e), Box::new(i), line) } else { Expr::Slice(Box::new(e), items) };
            } else { return Ok(e) }
        }
    }
    fn primary(&mut self) -> R<Expr> {
        let line = self.line();
        match self.next() {
            Tok::Num(n) => Ok(Expr::Num(n)), Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Op("(") => { let mut v = vec![]; loop { if self.eat(")") { break } v.push(self.expr()?); if !self.eat(",") { self.need(")")?; if v.len() == 1 { return Ok(v.pop().unwrap()) } break } } Ok(Expr::Tuple(v)) }
            Tok::Op("[") => { let mut v = vec![]; loop { if self.eat("]") { break } v.push(self.expr()?); if !self.eat(",") { self.need("]")?; break } } Ok(Expr::Vector(v)) }
            Tok::Op("{") => {
                let mut v = vec![];
                loop {
                    if self.eat("}") { break }
                    let k = match self.next() { Tok::Id(s) | Tok::Str(s) => s, Tok::Num(n) => super::num_str(n).as_str().into(), t => return self.err(format!("bad hash key {t:?}")) };
                    self.need(":")?; v.push((k, self.expr()?)); if !self.eat(",") { self.need("}")?; break }
                }
                Ok(Expr::Hash(v))
            }
            Tok::Id(k) => match &*k {
                "nil" => Ok(Expr::Nil), "break" => Ok(Expr::Break), "continue" => Ok(Expr::Continue),
                "return" => Ok(Expr::Return(if self.is(";") || self.is("}") || *self.peek() == Tok::Eof { None } else { Some(Box::new(self.expr()?)) })),
                "func" => {
                    // `func name(...) {}` is accepted as well as the anonymous form.
                    if matches!((self.peek(), &self.t[self.p + 1].0), (Tok::Id(_), Tok::Op("("))) && matches!(self.t[self.p + 2].0, Tok::Op(")")) { self.next(); }
                    let mut params = vec![]; let mut rest = None;
                    if self.eat("(") { loop { if self.eat(")") { break } let n = self.ident()?; if self.eat("...") { rest = Some(n) } else { let d = if self.eat("=") { Some(self.cond()?) } else { None }; params.push((n, d)) } if !self.eat(",") { self.need(")")?; break } } }
                    let body = if self.eat("{") { self.block_until(Some("}"))? } else if [",", ")", "}", "]", ";"].iter().any(|o| self.is(o)) { vec![] } else { vec![self.expr()?] };
                    Ok(Expr::Func(Rc::new(FuncDef { params, rest, body, file: self.file.clone(), line })))
                }
                _ => Ok(Expr::Id(k, line)),
            },
            t => self.err(format!("unexpected {t:?}")),
        }
    }
}
