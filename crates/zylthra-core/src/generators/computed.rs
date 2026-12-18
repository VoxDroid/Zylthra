use std::collections::HashMap;

use crate::error::{Result, ZylthraError};
use crate::schema::CellValue;

const MAX_AST_NODES: usize = 100;
const MAX_DEPTH: usize = 20;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Str(String),
    Bool(bool),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Not,
    LParen,
    RParen,
    Comma,
}

#[derive(Debug, Clone)]
enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Var(String),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

pub fn validate_expression(input: &str) -> Result<()> {
    let _ = parse_expression(input)?;
    Ok(())
}

pub fn eval_expression(input: &str, row: &HashMap<String, CellValue>) -> Result<CellValue> {
    let ast = parse_expression(input)?;
    eval_node(&ast, row)
}

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '=' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::Eq);
                i += 2;
            }
            '!' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::Ne);
                i += 2;
            }
            '!' => {
                tokens.push(Token::Not);
                i += 1;
            }
            '<' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::Le);
                i += 2;
            }
            '<' => {
                tokens.push(Token::Lt);
                i += 1;
            }
            '>' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                tokens.push(Token::Ge);
                i += 2;
            }
            '>' => {
                tokens.push(Token::Gt);
                i += 1;
            }
            '&' if i + 1 < chars.len() && chars[i + 1] == '&' => {
                tokens.push(Token::And);
                i += 2;
            }
            '|' if i + 1 < chars.len() && chars[i + 1] == '|' => {
                tokens.push(Token::Or);
                i += 2;
            }
            '\'' | '"' => {
                let quote = c;
                i += 1;
                let mut s = String::new();
                while i < chars.len() && chars[i] != quote {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                if i >= chars.len() {
                    return Err(ZylthraError::Expression(
                        "unterminated string literal".into(),
                    ));
                }
                i += 1;
                tokens.push(Token::Str(s));
            }
            d if d.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                let n: f64 = raw
                    .parse()
                    .map_err(|_| ZylthraError::Expression(format!("invalid number '{raw}'")))?;
                if !n.is_finite() {
                    return Err(ZylthraError::Expression(format!(
                        "non-finite number '{raw}'"
                    )));
                }
                tokens.push(Token::Number(n));
            }
            a if a.is_ascii_alphabetic() || a == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.as_str() {
                    "true" => tokens.push(Token::Bool(true)),
                    "false" => tokens.push(Token::Bool(false)),
                    "and" => tokens.push(Token::And),
                    "or" => tokens.push(Token::Or),
                    "not" => tokens.push(Token::Not),
                    _ => tokens.push(Token::Ident(word)),
                }
            }
            other => {
                return Err(ZylthraError::Expression(format!(
                    "disallowed character '{other}' in expression"
                )));
            }
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    nodes: usize,
}

impl Parser {
    fn bump_node(&mut self) -> Result<()> {
        self.nodes += 1;
        if self.nodes > MAX_AST_NODES {
            return Err(ZylthraError::Expression(format!(
                "expression exceeds max AST node budget ({MAX_AST_NODES})"
            )));
        }
        Ok(())
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn parse_or(&mut self, depth: usize) -> Result<Expr> {
        if depth > MAX_DEPTH {
            return Err(ZylthraError::Expression(
                "expression nesting too deep".into(),
            ));
        }
        let mut left = self.parse_and(depth)?;
        while matches!(self.peek(), Some(Token::Or)) {
            self.pos += 1;
            self.bump_node()?;
            let right = self.parse_and(depth)?;
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self, depth: usize) -> Result<Expr> {
        let mut left = self.parse_eq(depth)?;
        while matches!(self.peek(), Some(Token::And)) {
            self.pos += 1;
            self.bump_node()?;
            let right = self.parse_eq(depth)?;
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_eq(&mut self, depth: usize) -> Result<Expr> {
        let mut left = self.parse_rel(depth)?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Eq => BinOp::Eq,
                Token::Ne => BinOp::Ne,
                _ => break,
            };
            self.pos += 1;
            self.bump_node()?;
            let right = self.parse_rel(depth)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_rel(&mut self, depth: usize) -> Result<Expr> {
        let mut left = self.parse_add(depth)?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Lt => BinOp::Lt,
                Token::Le => BinOp::Le,
                Token::Gt => BinOp::Gt,
                Token::Ge => BinOp::Ge,
                _ => break,
            };
            self.pos += 1;
            self.bump_node()?;
            let right = self.parse_add(depth)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_add(&mut self, depth: usize) -> Result<Expr> {
        let mut left = self.parse_mul(depth)?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            self.bump_node()?;
            let right = self.parse_mul(depth)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self, depth: usize) -> Result<Expr> {
        let mut left = self.parse_unary(depth)?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                Token::Percent => BinOp::Mod,
                _ => break,
            };
            self.pos += 1;
            self.bump_node()?;
            let right = self.parse_unary(depth)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<Expr> {
        match self.peek() {
            Some(Token::Minus) => {
                self.pos += 1;
                self.bump_node()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(self.parse_unary(depth)?),
                })
            }
            Some(Token::Not) => {
                self.pos += 1;
                self.bump_node()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(self.parse_unary(depth)?),
                })
            }
            _ => self.parse_primary(depth + 1),
        }
    }

    fn parse_primary(&mut self, depth: usize) -> Result<Expr> {
        self.bump_node()?;
        match self.peek().cloned() {
            Some(Token::Number(n)) => {
                self.pos += 1;
                Ok(Expr::Num(n))
            }
            Some(Token::Str(s)) => {
                self.pos += 1;
                Ok(Expr::Str(s))
            }
            Some(Token::Bool(b)) => {
                self.pos += 1;
                Ok(Expr::Bool(b))
            }
            Some(Token::Ident(name)) => {
                self.pos += 1;
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_or(depth + 1)?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        return Err(ZylthraError::Expression(format!(
                            "missing ')' in call to '{name}'"
                        )));
                    }
                    self.pos += 1;
                    validate_allowed_func(&name)?;
                    Ok(Expr::Call { name, args })
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Some(Token::LParen) => {
                self.pos += 1;
                let expr = self.parse_or(depth + 1)?;
                if !matches!(self.peek(), Some(Token::RParen)) {
                    return Err(ZylthraError::Expression("missing closing ')'".into()));
                }
                self.pos += 1;
                Ok(expr)
            }
            _ => Err(ZylthraError::Expression(
                "unexpected end of expression".into(),
            )),
        }
    }
}

fn validate_allowed_func(name: &str) -> Result<()> {
    match name {
        "if" | "round" | "abs" | "min" | "max" | "clamp" | "lower" | "upper" | "concat"
        | "coalesce" | "len" => Ok(()),
        _ => Err(ZylthraError::Expression(format!(
            "function '{name}' is not in the safe whitelist"
        ))),
    }
}

fn parse_expression(input: &str) -> Result<Expr> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Err(ZylthraError::Expression(
            "expression cannot be empty".into(),
        ));
    }
    let mut parser = Parser {
        tokens,
        pos: 0,
        nodes: 0,
    };
    let expr = parser.parse_or(0)?;
    if parser.pos != parser.tokens.len() {
        return Err(ZylthraError::Expression(
            "unexpected trailing tokens in expression".into(),
        ));
    }
    Ok(expr)
}

fn to_bool(v: &CellValue) -> bool {
    match v {
        CellValue::Bool(b) => *b,
        CellValue::Int(i) => *i != 0,
        CellValue::Float(f) => *f != 0.0 && !f.is_nan(),
        CellValue::String(s) => !s.is_empty() && s != "false",
        CellValue::Null => false,
    }
}

fn eval_node(expr: &Expr, row: &HashMap<String, CellValue>) -> Result<CellValue> {
    match expr {
        Expr::Num(n) => Ok(CellValue::Float(*n)),
        Expr::Str(s) => Ok(CellValue::String(s.clone())),
        Expr::Bool(b) => Ok(CellValue::Bool(*b)),
        Expr::Var(name) => Ok(row.get(name).cloned().unwrap_or(CellValue::Null)),
        Expr::Unary { op, expr } => {
            let v = eval_node(expr, row)?;
            match op {
                UnaryOp::Neg => Ok(v
                    .as_f64()
                    .map(|n| CellValue::Float(-n))
                    .unwrap_or(CellValue::Null)),
                UnaryOp::Not => Ok(CellValue::Bool(!to_bool(&v))),
            }
        }
        Expr::Binary { op, left, right } => {
            if matches!(op, BinOp::And) {
                let l = eval_node(left, row)?;
                if !to_bool(&l) {
                    return Ok(CellValue::Bool(false));
                }
                let r = eval_node(right, row)?;
                return Ok(CellValue::Bool(to_bool(&r)));
            }
            if matches!(op, BinOp::Or) {
                let l = eval_node(left, row)?;
                if to_bool(&l) {
                    return Ok(CellValue::Bool(true));
                }
                let r = eval_node(right, row)?;
                return Ok(CellValue::Bool(to_bool(&r)));
            }
            let l = eval_node(left, row)?;
            let r = eval_node(right, row)?;
            match op {
                BinOp::And | BinOp::Or => unreachable!(),
                BinOp::Eq => Ok(CellValue::Bool(values_equal(&l, &r))),
                BinOp::Ne => Ok(CellValue::Bool(!values_equal(&l, &r))),
                BinOp::Lt => Ok(CellValue::Bool(
                    l.as_f64().zip(r.as_f64()).is_some_and(|(a, b)| a < b),
                )),
                BinOp::Le => Ok(CellValue::Bool(
                    l.as_f64().zip(r.as_f64()).is_some_and(|(a, b)| a <= b),
                )),
                BinOp::Gt => Ok(CellValue::Bool(
                    l.as_f64().zip(r.as_f64()).is_some_and(|(a, b)| a > b),
                )),
                BinOp::Ge => Ok(CellValue::Bool(
                    l.as_f64().zip(r.as_f64()).is_some_and(|(a, b)| a >= b),
                )),
                BinOp::Add => match (&l, &r) {
                    (CellValue::String(a), CellValue::String(b)) => {
                        Ok(CellValue::String(format!("{a}{b}")))
                    }
                    _ => Ok(l
                        .as_f64()
                        .zip(r.as_f64())
                        .map(|(a, b)| CellValue::Float(a + b))
                        .unwrap_or(CellValue::Null)),
                },
                BinOp::Sub => Ok(l
                    .as_f64()
                    .zip(r.as_f64())
                    .map(|(a, b)| CellValue::Float(a - b))
                    .unwrap_or(CellValue::Null)),
                BinOp::Mul => Ok(l
                    .as_f64()
                    .zip(r.as_f64())
                    .map(|(a, b)| CellValue::Float(a * b))
                    .unwrap_or(CellValue::Null)),
                BinOp::Div => Ok(l
                    .as_f64()
                    .zip(r.as_f64())
                    .and_then(|(a, b)| {
                        if b == 0.0 || !b.is_finite() {
                            None
                        } else {
                            let res = a / b;
                            res.is_finite().then_some(CellValue::Float(res))
                        }
                    })
                    .unwrap_or(CellValue::Null)),
                BinOp::Mod => Ok(l
                    .as_f64()
                    .zip(r.as_f64())
                    .and_then(|(a, b)| {
                        if b == 0.0 || !b.is_finite() {
                            None
                        } else {
                            let res = a % b;
                            res.is_finite().then_some(CellValue::Float(res))
                        }
                    })
                    .unwrap_or(CellValue::Null)),
            }
        }
        Expr::Call { name, args } => {
            if name == "if" {
                if args.len() != 3 {
                    return Err(ZylthraError::Expression("if() requires 3 arguments".into()));
                }
                let cond = eval_node(&args[0], row)?;
                return if to_bool(&cond) {
                    eval_node(&args[1], row)
                } else {
                    eval_node(&args[2], row)
                };
            }
            let vals: Vec<CellValue> = args
                .iter()
                .map(|a| eval_node(a, row))
                .collect::<Result<_>>()?;
            match name.as_str() {
                "round" => {
                    let Some(v) = vals.first().and_then(CellValue::as_f64) else {
                        return Ok(CellValue::Null);
                    };
                    if !v.is_finite() {
                        return Ok(CellValue::Null);
                    }
                    let d = vals.get(1).and_then(CellValue::as_f64).unwrap_or(0.0) as i32;
                    let factor = 10_f64.powi(d.clamp(0, 8));
                    Ok(CellValue::Float((v * factor).round() / factor))
                }
                "abs" => match vals.first().and_then(CellValue::as_f64) {
                    Some(v) if v.is_finite() => Ok(CellValue::Float(v.abs())),
                    _ => Ok(CellValue::Null),
                },
                "min" => match (
                    vals.first().and_then(CellValue::as_f64),
                    vals.get(1).and_then(CellValue::as_f64),
                ) {
                    (Some(a), Some(b)) => Ok(CellValue::Float(a.min(b))),
                    _ => Ok(CellValue::Null),
                },
                "max" => match (
                    vals.first().and_then(CellValue::as_f64),
                    vals.get(1).and_then(CellValue::as_f64),
                ) {
                    (Some(a), Some(b)) => Ok(CellValue::Float(a.max(b))),
                    _ => Ok(CellValue::Null),
                },
                "clamp" => {
                    if vals.len() != 3 {
                        return Err(ZylthraError::Expression(
                            "clamp() requires 3 arguments: clamp(value, min, max)".into(),
                        ));
                    }
                    match (vals[0].as_f64(), vals[1].as_f64(), vals[2].as_f64()) {
                        (Some(v), Some(lo), Some(hi))
                            if v.is_finite() && lo.is_finite() && hi.is_finite() =>
                        {
                            if lo > hi {
                                return Err(ZylthraError::Expression(
                                    "clamp() min bound cannot exceed max bound".into(),
                                ));
                            }
                            Ok(CellValue::Float(v.clamp(lo, hi)))
                        }
                        _ => Ok(CellValue::Null),
                    }
                }
                "lower" => Ok(CellValue::String(
                    vals.first()
                        .map(CellValue::as_display_string)
                        .unwrap_or_default()
                        .to_lowercase(),
                )),
                "upper" => Ok(CellValue::String(
                    vals.first()
                        .map(CellValue::as_display_string)
                        .unwrap_or_default()
                        .to_uppercase(),
                )),
                "concat" => {
                    let s: String = vals.iter().map(CellValue::as_display_string).collect();
                    Ok(CellValue::String(s.chars().take(10_000).collect()))
                }
                "coalesce" => {
                    for v in vals {
                        if !v.is_null() {
                            return Ok(v);
                        }
                    }
                    Ok(CellValue::Null)
                }
                "len" => Ok(CellValue::Int(
                    vals.first()
                        .map(|v| v.as_display_string().chars().count() as i64)
                        .unwrap_or(0),
                )),
                _ => Err(ZylthraError::Expression(format!(
                    "unknown function '{name}'"
                ))),
            }
        }
    }
}

fn values_equal(l: &CellValue, r: &CellValue) -> bool {
    match (l, r) {
        (CellValue::Null, CellValue::Null) => true,
        (CellValue::Null, _) | (_, CellValue::Null) => false,
        (CellValue::Bool(a), CellValue::Bool(b)) => a == b,
        (CellValue::String(a), CellValue::String(b)) => a == b,
        _ => match (l.as_f64(), r.as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            _ => l.as_display_string() == r.as_display_string(),
        },
    }
}
