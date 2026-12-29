//! Expressions a simulation rule evaluates on every element
//! ([`crate::rules`]): numbers, `@name` for an element's value or its
//! own state (`@x`, `@vy`, `@age`, ...), `frame`, `time`, `dt`, `pi`,
//! arithmetic, comparisons (1 true, 0 false), `&&`, `||`, `!`, and a few
//! functions (`abs`, `min`, `max`, `clamp`, `sqrt`, `sin`, `cos`,
//! `floor`, `smoothstep`, `if`, `rand()`, `near(Item)`, `posx(Item)`,
//! `posy(Item)`, `posz(Item)` (where the item is),
//! `around(@name, radius)`: the largest `@name` of the other elements of
//! the same list within `radius` metres, which is how a value spreads,
//! and what a field holds where the element is: `density(Smoke)`,
//! `temperature(Smoke)`, `fuel(Smoke)`, `flowx(Smoke)`, `flowy(Smoke)`,
//! `flowz(Smoke)` from a smoke domain, `dist(Item)`, the distance to
//! a body's surface (below 0 inside it), and from a liquid
//! `depth(Liquid)`, how deep under its surface (below 0 above it), and
//! `flowx(Liquid)`, ... (liquid_field.rs)).
//!
//! The language is Operandi's own and *provisional* (PHYS-Q30).

use std::fmt;

/// Element state an expression reads with `@`: position, velocity, speed,
/// age and id. Every other `@name` is a value.
pub const OWN: [&str; 9] = ["x", "y", "z", "vx", "vy", "vz", "speed", "age", "id"];
/// Element state a rule may write besides values: its velocity.
pub const WRITABLE_OWN: [&str; 3] = ["vx", "vy", "vz"];

/// Deepest nesting a parsed expression may have; guards the stack.
const MAX_DEPTH: usize = 64;
/// Longest expression text, characters.
pub const MAX_LEN: usize = 2000;

/// A parsed expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f32),
    /// An element's own state, by its index in [`OWN`].
    Own(usize),
    /// An element's value, by its index in [`Parsed::values`].
    Value(usize),
    Global(Global),
    /// `near(Item)`: distance to the point, by its index in
    /// [`Parsed::points`].
    Near(usize),
    /// `posx(Item)`, `posy(Item)`, `posz(Item)`: the point's place on
    /// one axis, by its index in [`Parsed::points`] and the axis.
    Pos(usize, usize),
    /// `around(@name, radius)`, by its index in [`Parsed::arounds`].
    Around(usize),
    /// `density(Item)`, `dist(Item)`, ...: what the item's field holds
    /// where the element is, by the item's index in [`Parsed::fields`].
    Field(usize, FieldRead),
    Rand,
    Unary(Op1, Box<Expr>),
    Binary(Op2, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
}

/// What a field function reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldRead {
    /// A smoke domain's density.
    Density,
    /// A smoke domain's temperature, kelvin above ambient.
    Temperature,
    /// A smoke domain's unburnt fuel.
    Fuel,
    /// A smoke domain's air velocity along an axis (0 x, 1 y, 2 z), m/s.
    Flow(usize),
    /// The distance to a body's surface, metres; below 0 inside.
    Distance,
    /// How deep under a liquid's surface, metres; below 0 above it.
    Depth,
}

impl FieldRead {
    /// The function that reads it, by its name.
    pub fn of(name: &str) -> Option<FieldRead> {
        Some(match name {
            "density" => FieldRead::Density,
            "temperature" => FieldRead::Temperature,
            "fuel" => FieldRead::Fuel,
            "flowx" => FieldRead::Flow(0),
            "flowy" => FieldRead::Flow(1),
            "flowz" => FieldRead::Flow(2),
            "dist" => FieldRead::Distance,
            "depth" => FieldRead::Depth,
            _ => return None,
        })
    }

    /// The function's name.
    pub fn name(self) -> &'static str {
        match self {
            FieldRead::Density => "density",
            FieldRead::Temperature => "temperature",
            FieldRead::Fuel => "fuel",
            FieldRead::Flow(0) => "flowx",
            FieldRead::Flow(1) => "flowy",
            FieldRead::Flow(_) => "flowz",
            FieldRead::Distance => "dist",
            FieldRead::Depth => "depth",
        }
    }

    /// Whether it reads a smoke domain (else a body).
    pub fn from_smoke(self) -> bool {
        !matches!(self, FieldRead::Distance | FieldRead::Depth)
    }

    /// Whether it can read the field of `source`: a smoke domain's
    /// density, temperature, fuel and flow, a body's distance, a liquid's
    /// depth and flow.
    pub fn reads(self, source: crate::rule_fields::FieldSource) -> bool {
        use crate::rule_fields::FieldSource;
        match source {
            FieldSource::Smoke(_) => self.from_smoke(),
            FieldSource::Body(_) => self == FieldRead::Distance,
            FieldSource::Liquid(_) => matches!(self, FieldRead::Depth | FieldRead::Flow(_)),
        }
    }

    /// What it reads, for a refusal: "a smoke domain", "a body" or
    /// "a liquid".
    pub fn wants(self) -> &'static str {
        match self {
            FieldRead::Distance => "a body",
            FieldRead::Depth => "a liquid",
            FieldRead::Flow(_) => "a smoke domain or a liquid",
            _ => "a smoke domain",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Global {
    Frame,
    Time,
    Dt,
    Pi,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op1 {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op2 {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Func {
    Abs,
    Min,
    Max,
    Clamp,
    Sqrt,
    Sin,
    Cos,
    Floor,
    Smoothstep,
    If,
}

impl Func {
    fn of(name: &str) -> Option<(Func, usize)> {
        Some(match name {
            "abs" => (Func::Abs, 1),
            "min" => (Func::Min, 2),
            "max" => (Func::Max, 2),
            "clamp" => (Func::Clamp, 3),
            "sqrt" => (Func::Sqrt, 1),
            "sin" => (Func::Sin, 1),
            "cos" => (Func::Cos, 1),
            "floor" => (Func::Floor, 1),
            "smoothstep" => (Func::Smoothstep, 3),
            "if" => (Func::If, 3),
            _ => return None,
        })
    }
}

/// An expression with the value names and the points it reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub expr: Expr,
    /// The `@name` values it reads, each once.
    pub values: Vec<String>,
    /// The items `near()` and `posx()`/`posy()`/`posz()` name, each
    /// once.
    pub points: Vec<String>,
    /// The values and radii `around()` reads, each pair once.
    pub arounds: Vec<(String, f32)>,
    /// The items the field functions name, each once.
    pub fields: Vec<String>,
}

impl Parsed {
    /// Every field function's item (its index in `fields`) with what it
    /// reads there, each pair once.
    pub fn field_reads(&self) -> Vec<(usize, FieldRead)> {
        let mut out = Vec::new();
        reads_in(&self.expr, &mut out);
        out
    }
}

fn reads_in(e: &Expr, out: &mut Vec<(usize, FieldRead)>) {
    match e {
        Expr::Field(k, r) if !out.contains(&(*k, *r)) => out.push((*k, *r)),
        Expr::Unary(_, a) => reads_in(a, out),
        Expr::Binary(_, a, b) => {
            reads_in(a, out);
            reads_in(b, out);
        }
        Expr::Call(_, args) => args.iter().for_each(|a| reads_in(a, out)),
        _ => {}
    }
}

/// Why a text isn't an expression, with where.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseError {
    pub at: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at character {})", self.message, self.at + 1)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f32),
    At(String),
    Name(String),
    Text(String),
    Sym(&'static str),
}

const SYMBOLS: [&str; 19] = [
    "<=", ">=", "==", "!=", "&&", "||", "<", ">", "+", "-", "*", "/", "%", "^", "(", ")", ",", "!",
    "=",
];

fn tokens(text: &str) -> Result<Vec<(usize, Token)>, ParseError> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let word = |i: &mut usize| {
        let start = *i;
        while *i < chars.len() && (chars[*i].is_ascii_alphanumeric() || chars[*i] == '_') {
            *i += 1;
        }
        chars[start..*i].iter().collect::<String>()
    };
    while i < chars.len() {
        let c = chars[i];
        let at = i;
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit()
            || (c == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                i += 1;
                if i < chars.len() && (chars[i] == '-' || chars[i] == '+') {
                    i += 1;
                }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let s: String = chars[at..i].iter().collect();
            let n = s.parse().map_err(|_| ParseError {
                at,
                message: format!("{s} isn't a number"),
            })?;
            out.push((at, Token::Number(n)));
        } else if c == '@' {
            i += 1;
            let name = word(&mut i);
            if name.is_empty() {
                return Err(ParseError {
                    at,
                    message: "@ needs a name after it".into(),
                });
            }
            out.push((at, Token::At(name)));
        } else if c.is_ascii_alphabetic() || c == '_' {
            out.push((at, Token::Name(word(&mut i))));
        } else if c == '"' {
            let end = (chars[i + 1..].iter().position(|&d| d == '"')).ok_or(ParseError {
                at,
                message: "a quote isn't closed".into(),
            })?;
            out.push((at, Token::Text(chars[i + 1..i + 1 + end].iter().collect())));
            i += end + 2;
        } else {
            let rest: String = chars[i..chars.len().min(i + 2)].iter().collect();
            let sym = (SYMBOLS.iter())
                .find(|s| rest.starts_with(**s))
                .ok_or(ParseError {
                    at,
                    message: format!("{c} isn't understood here"),
                })?;
            i += sym.chars().count();
            out.push((at, Token::Sym(sym)));
        }
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<(usize, Token)>,
    at: usize,
    end: usize,
    values: Vec<String>,
    points: Vec<String>,
    arounds: Vec<(String, f32)>,
    fields: Vec<String>,
    depth: usize,
}

/// Parses `text` into an expression.
pub fn parse(text: &str) -> Result<Parsed, ParseError> {
    if text.chars().count() > MAX_LEN {
        return Err(ParseError {
            at: MAX_LEN,
            message: format!("an expression is at most {MAX_LEN} characters"),
        });
    }
    let mut p = Parser {
        tokens: tokens(text)?,
        at: 0,
        end: text.chars().count(),
        values: Vec::new(),
        points: Vec::new(),
        arounds: Vec::new(),
        fields: Vec::new(),
        depth: 0,
    };
    if p.tokens.is_empty() {
        return Err(ParseError {
            at: 0,
            message: "the expression is empty".into(),
        });
    }
    let expr = p.or()?;
    if p.at < p.tokens.len() {
        return Err(p.error("this isn't understood here"));
    }
    Ok(Parsed {
        expr,
        values: p.values,
        points: p.points,
        arounds: p.arounds,
        fields: p.fields,
    })
}

impl Parser {
    fn error(&self, message: &str) -> ParseError {
        ParseError {
            at: self.tokens.get(self.at).map_or(self.end, |t| t.0),
            message: message.into(),
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at).map(|t| &t.1)
    }

    fn eat(&mut self, sym: &str) -> bool {
        if self.peek() == Some(&Token::Sym(symbol(sym))) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, sym: &str) -> Result<(), ParseError> {
        if self.eat(sym) {
            Ok(())
        } else {
            Err(self.error(&format!("{sym} expected here")))
        }
    }

    fn binary(
        &mut self,
        ops: &[(&str, Op2)],
        next: fn(&mut Parser) -> Result<Expr, ParseError>,
    ) -> Result<Expr, ParseError> {
        let mut left = next(self)?;
        'more: loop {
            for (sym, op) in ops {
                if self.eat(sym) {
                    let right = next(self)?;
                    left = Expr::Binary(*op, Box::new(left), Box::new(right));
                    continue 'more;
                }
            }
            return Ok(left);
        }
    }

    fn or(&mut self) -> Result<Expr, ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("the expression is nested too deeply"));
        }
        let e = self.binary(&[("||", Op2::Or)], Parser::and);
        self.depth -= 1;
        e
    }

    fn and(&mut self) -> Result<Expr, ParseError> {
        self.binary(&[("&&", Op2::And)], Parser::compare)
    }

    fn compare(&mut self) -> Result<Expr, ParseError> {
        let ops = [
            ("<=", Op2::Le),
            (">=", Op2::Ge),
            ("==", Op2::Eq),
            ("!=", Op2::Ne),
            ("<", Op2::Lt),
            (">", Op2::Gt),
        ];
        let left = self.sum()?;
        for (sym, op) in ops {
            if self.eat(sym) {
                let right = self.sum()?;
                return Ok(Expr::Binary(op, Box::new(left), Box::new(right)));
            }
        }
        if self.peek() == Some(&Token::Sym("=")) {
            return Err(self.error("use == to compare"));
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Expr, ParseError> {
        self.binary(&[("+", Op2::Add), ("-", Op2::Sub)], Parser::product)
    }

    fn product(&mut self) -> Result<Expr, ParseError> {
        self.binary(
            &[("*", Op2::Mul), ("/", Op2::Div), ("%", Op2::Rem)],
            Parser::unary,
        )
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat("-") {
            return Ok(Expr::Unary(Op1::Neg, Box::new(self.unary()?)));
        }
        if self.eat("!") {
            return Ok(Expr::Unary(Op1::Not, Box::new(self.unary()?)));
        }
        let base = self.atom()?;
        if self.eat("^") {
            let exponent = self.unary()?;
            return Ok(Expr::Binary(Op2::Pow, Box::new(base), Box::new(exponent)));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Expr, ParseError> {
        let Some(token) = self.peek().cloned() else {
            return Err(self.error("the expression ends too soon"));
        };
        self.at += 1;
        match token {
            Token::Number(n) => Ok(Expr::Number(n)),
            Token::At(name) => Ok(match OWN.iter().position(|o| *o == name) {
                Some(k) => Expr::Own(k),
                None => Expr::Value(index_of(&mut self.values, &name)),
            }),
            Token::Sym("(") => {
                let e = self.or()?;
                self.expect(")")?;
                Ok(e)
            }
            Token::Name(name) => self.name(&name),
            _ => {
                self.at -= 1;
                Err(self.error("a number, @name, name or ( expected here"))
            }
        }
    }

    fn name(&mut self, name: &str) -> Result<Expr, ParseError> {
        let global = match name {
            "frame" => Some(Global::Frame),
            "time" => Some(Global::Time),
            "dt" => Some(Global::Dt),
            "pi" => Some(Global::Pi),
            _ => None,
        };
        if let Some(g) = global {
            return Ok(Expr::Global(g));
        }
        self.at -= 1;
        let unknown = self.error(&format!(
            "{name} isn't known: values start with @, functions need ( )"
        ));
        self.at += 1;
        if !self.eat("(") {
            return Err(unknown);
        }
        match name {
            "rand" => {
                self.expect(")")?;
                Ok(Expr::Rand)
            }
            "near" | "posx" | "posy" | "posz" => {
                let item = self.item(name)?;
                let k = index_of(&mut self.points, &item);
                Ok(match name {
                    "posx" => Expr::Pos(k, 0),
                    "posy" => Expr::Pos(k, 1),
                    "posz" => Expr::Pos(k, 2),
                    _ => Expr::Near(k),
                })
            }
            "around" => self.around(),
            _ => {
                if let Some(read) = FieldRead::of(name) {
                    let item = self.item(name)?;
                    return Ok(Expr::Field(index_of(&mut self.fields, &item), read));
                }
                let (func, count) = Func::of(name).ok_or(unknown)?;
                let mut args = Vec::new();
                loop {
                    args.push(self.or()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.expect(")")?;
                if args.len() != count {
                    return Err(self.error(&format!("{name} takes {count} numbers")));
                }
                Ok(Expr::Call(func, args))
            }
        }
    }
}

impl Parser {
    /// The rest of `name(Item)` after its `(`: the item's name, bare or
    /// in quotes.
    fn item(&mut self, name: &str) -> Result<String, ParseError> {
        let item = match self.peek().cloned() {
            Some(Token::Name(n) | Token::Text(n)) if !n.is_empty() => n,
            _ => return Err(self.error(&format!("{name}( ) takes an item's name"))),
        };
        self.at += 1;
        self.expect(")")?;
        Ok(item)
    }

    /// The rest of `around(@name, radius)` after its `(`: the radius is a
    /// number above 0, so the neighbours can be found once for all.
    fn around(&mut self) -> Result<Expr, ParseError> {
        let wrong = "around( ) takes a value and a radius: around(@name, 0.05)";
        let name = match self.peek().cloned() {
            Some(Token::At(n)) if !OWN.contains(&n.as_str()) => n,
            _ => return Err(self.error(wrong)),
        };
        self.at += 1;
        self.expect(",")?;
        let radius = match self.peek().cloned() {
            Some(Token::Number(r)) if r > 0.0 && r.is_finite() => r,
            _ => return Err(self.error(wrong)),
        };
        self.at += 1;
        self.expect(")")?;
        let key = (name, radius);
        let k = match self.arounds.iter().position(|a| *a == key) {
            Some(k) => k,
            None => {
                self.arounds.push(key);
                self.arounds.len() - 1
            }
        };
        Ok(Expr::Around(k))
    }
}

fn symbol(sym: &str) -> &'static str {
    SYMBOLS.iter().find(|s| **s == sym).copied().unwrap_or("")
}

fn index_of(list: &mut Vec<String>, name: &str) -> usize {
    match list.iter().position(|n| n == name) {
        Some(k) => k,
        None => {
            list.push(name.to_string());
            list.len() - 1
        }
    }
}

/// What an expression reads while it runs on one element.
pub trait Scope {
    fn own(&self, k: usize) -> f32;
    fn value(&self, k: usize) -> f32;
    fn global(&self, g: Global) -> f32;
    fn near(&self, k: usize) -> f32;
    /// Where point `k` is along `axis` (0 x, 1 y, 2 z).
    fn pos(&self, k: usize, axis: usize) -> f32;
    fn around(&self, k: usize) -> f32;
    fn rand(&self) -> f32;
    /// What field `k` (its index in [`Parsed::fields`]) holds where the
    /// element is.
    fn field(&self, k: usize, read: FieldRead) -> f32;
}

fn truth(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

/// The expression's value on the element `scope` describes. Nothing in it
/// panics: a division by zero or a root of a negative number gives 0.
pub fn eval(e: &Expr, scope: &dyn Scope) -> f32 {
    let v = match e {
        Expr::Number(n) => *n,
        Expr::Own(k) => scope.own(*k),
        Expr::Value(k) => scope.value(*k),
        Expr::Global(g) => scope.global(*g),
        Expr::Near(k) => scope.near(*k),
        Expr::Pos(k, axis) => scope.pos(*k, *axis),
        Expr::Around(k) => scope.around(*k),
        Expr::Field(k, read) => scope.field(*k, *read),
        Expr::Rand => scope.rand(),
        Expr::Unary(Op1::Neg, a) => -eval(a, scope),
        Expr::Unary(Op1::Not, a) => truth(eval(a, scope) == 0.0),
        Expr::Binary(op, a, b) => {
            let a = eval(a, scope);
            match op {
                Op2::And => return truth(a != 0.0 && eval(b, scope) != 0.0),
                Op2::Or => return truth(a != 0.0 || eval(b, scope) != 0.0),
                _ => binary(*op, a, eval(b, scope)),
            }
        }
        Expr::Call(f, args) => {
            let a: Vec<f32> = args.iter().map(|x| eval(x, scope)).collect();
            call(*f, &a)
        }
    };
    if v.is_finite() { v } else { 0.0 }
}

fn binary(op: Op2, a: f32, b: f32) -> f32 {
    match op {
        Op2::Add => a + b,
        Op2::Sub => a - b,
        Op2::Mul => a * b,
        Op2::Div => a / b,
        Op2::Rem => a % b,
        Op2::Pow => a.powf(b),
        Op2::Lt => truth(a < b),
        Op2::Le => truth(a <= b),
        Op2::Gt => truth(a > b),
        Op2::Ge => truth(a >= b),
        Op2::Eq => truth(a == b),
        Op2::Ne => truth(a != b),
        Op2::And | Op2::Or => unreachable!("handled with short-circuit"),
    }
}

fn call(f: Func, a: &[f32]) -> f32 {
    match f {
        Func::Abs => a[0].abs(),
        Func::Min => a[0].min(a[1]),
        Func::Max => a[0].max(a[1]),
        Func::Clamp => a[0].max(a[1]).min(a[2]),
        Func::Sqrt => a[0].sqrt(),
        Func::Sin => a[0].sin(),
        Func::Cos => a[0].cos(),
        Func::Floor => a[0].floor(),
        Func::Smoothstep => {
            let t = ((a[2] - a[0]) / (a[1] - a[0])).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        }
        Func::If => {
            if a[0] != 0.0 {
                a[1]
            } else {
                a[2]
            }
        }
    }
}
