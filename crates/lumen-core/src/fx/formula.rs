//! Formulas for effect files: text in, a short list of steps out, run for
//! every light. There are no loops and no way to reach anything but the
//! numbers handed in, so a formula always ends and can only draw.

/// Most steps all the formulas of one effect may take together.
pub const MAX_STEPS: usize = 256;
/// Most `let` lines.
pub const MAX_LETS: usize = 16;
/// Lights worked out together on the canvas.
pub const BLOCK: usize = 64;
const MAX_STACK: usize = 16;
const MAX_DEPTH: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
enum One {
    Neg,
    Sin,
    Cos,
    Abs,
    Floor,
    Fract,
    Sqrt,
    Exp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Two {
    Add,
    Sub,
    Mul,
    Div,
    Less,
    More,
    LessEq,
    MoreEq,
    Min,
    Max,
    Step,
    Pow,
    Atan2,
    Len,
    Mod,
    Rand,
    Noise,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Three {
    Clamp,
    Mix,
    Smooth,
    If,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Number(f32),
    Input(u8),
    Let(u8),
    One(One),
    Two(Two),
    Three(Three),
    KeepLet(u8),
    Output(u8),
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn rand(a: f32, b: f32) -> f32 {
    crate::generator::hash(a.floor() as i32 as u32, b.floor() as i32 as u32)
}

/// Smooth random hills and valleys, 0..1, one per whole number each way.
fn noise(x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (a, b) = (ease(x - x0), ease(y - y0));
    let mix = |p: f32, q: f32, k: f32| p + (q - p) * k;
    mix(mix(rand(x0, y0), rand(x0 + 1.0, y0), a), mix(rand(x0, y0 + 1.0), rand(x0 + 1.0, y0 + 1.0), a), b)
}

impl One {
    #[inline(always)]
    fn of(self, a: f32) -> f32 {
        match self {
            One::Neg => -a,
            One::Sin => a.sin(),
            One::Cos => a.cos(),
            One::Abs => a.abs(),
            One::Floor => a.floor(),
            One::Fract => fract(a),
            One::Sqrt => a.sqrt(),
            One::Exp => a.exp(),
        }
    }
}

impl Two {
    #[inline(always)]
    fn of(self, a: f32, b: f32) -> f32 {
        let yes = |k: bool| if k { 1.0 } else { 0.0 };
        match self {
            Two::Add => a + b,
            Two::Sub => a - b,
            Two::Mul => a * b,
            Two::Div => a / b,
            Two::Less => yes(a < b),
            Two::More => yes(a > b),
            Two::LessEq => yes(a <= b),
            Two::MoreEq => yes(a >= b),
            Two::Min => a.min(b),
            Two::Max => a.max(b),
            Two::Step => yes(b >= a),
            Two::Pow => a.powf(b),
            Two::Atan2 => a.atan2(b),
            Two::Len => (a * a + b * b).sqrt(),
            Two::Mod => a - b * (a / b).floor(),
            Two::Rand => rand(a, b),
            Two::Noise => noise(a, b),
        }
    }
}

impl Three {
    #[inline(always)]
    fn of(self, a: f32, b: f32, c: f32) -> f32 {
        match self {
            // Not `f32::clamp`, which panics when the limits are the wrong way round.
            Three::Clamp => a.max(b).min(c),
            Three::Mix => a + (b - a) * c,
            Three::Smooth => {
                let t = ((c - a) / (b - a)).max(0.0).min(1.0);
                t * t * (3.0 - 2.0 * t)
            }
            Three::If => {
                if a != 0.0 {
                    b
                } else {
                    c
                }
            }
        }
    }
}

/// What a name followed by a bracket means, and how many values it takes.
#[derive(Clone, Copy)]
enum Call {
    One(One),
    Two(Two),
    Three(Three),
}

const CALLS: [(&str, Call); 21] = [
    ("sin", Call::One(One::Sin)),
    ("cos", Call::One(One::Cos)),
    ("abs", Call::One(One::Abs)),
    ("floor", Call::One(One::Floor)),
    ("fract", Call::One(One::Fract)),
    ("sqrt", Call::One(One::Sqrt)),
    ("exp", Call::One(One::Exp)),
    ("min", Call::Two(Two::Min)),
    ("max", Call::Two(Two::Max)),
    ("step", Call::Two(Two::Step)),
    ("pow", Call::Two(Two::Pow)),
    ("atan2", Call::Two(Two::Atan2)),
    ("len", Call::Two(Two::Len)),
    ("mod", Call::Two(Two::Mod)),
    ("rand", Call::Two(Two::Rand)),
    ("noise", Call::Two(Two::Noise)),
    ("clamp", Call::Three(Three::Clamp)),
    ("mix", Call::Three(Three::Mix)),
    ("smooth", Call::Three(Three::Smooth)),
    ("if", Call::Three(Three::If)),
    ("pi", Call::One(One::Neg)), // a name that is taken, never called
];

/// Is this name already a function (or `pi`)?
pub fn is_taken(name: &str) -> bool {
    CALLS.iter().any(|(n, _)| *n == name)
}

/// May this be the name of a setting or a `let`? Small letters, digits and _.
pub fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    s.len() <= 24 && c.next().is_some_and(|c| c.is_ascii_lowercase()) && c.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f32),
    Name(String),
    Sign(&'static str),
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let from = i;
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == b'.' {
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let n: f32 = text[from..i].parse().map_err(|_| format!("\"{}\" isn't a number", &text[from..i]))?;
            out.push(Token::Number(n));
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Token::Name(text[from..i].to_string()));
        } else {
            let sign = ["<=", ">=", "+", "-", "*", "/", "(", ")", ",", "<", ">"].into_iter().find(|s| b[i..].starts_with(s.as_bytes()));
            let Some(s) = sign else {
                let c = text[i..].chars().next().unwrap_or('?');
                return Err(format!("\"{c}\" can't be used in a formula"));
            };
            out.push(Token::Sign(s));
            i += s.len();
        }
    }
    Ok(out)
}

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    names: &'a [&'a str],
    lets: &'a [String],
    ops: &'a mut Vec<Op>,
    stack: usize,
}

impl Parser<'_> {
    fn is(&self, s: &str) -> bool {
        matches!(self.tokens.get(self.at), Some(Token::Sign(t)) if *t == s)
    }

    fn need(&mut self, s: &str) -> Result<(), String> {
        if self.is(s) {
            self.at += 1;
            return Ok(());
        }
        Err(match self.tokens.get(self.at) {
            None => format!("the formula ends too soon: \"{s}\" is missing"),
            Some(t) => format!("\"{s}\" was expected, not {}", show(t)),
        })
    }

    fn push(&mut self, op: Op) -> Result<(), String> {
        if self.ops.len() >= MAX_STEPS {
            return Err(format!("the formulas are too long: at most {MAX_STEPS} steps"));
        }
        let after = match op {
            Op::Number(_) | Op::Input(_) | Op::Let(_) => self.stack + 1,
            Op::One(_) => self.stack,
            Op::Two(_) | Op::KeepLet(_) | Op::Output(_) => self.stack - 1,
            Op::Three(_) => self.stack - 2,
        };
        if after > MAX_STACK {
            return Err("the formula is nested too deep".into());
        }
        self.stack = after;
        self.ops.push(op);
        Ok(())
    }

    /// `level` 0: comparisons, 1: + and -, 2: * and /.
    fn sum(&mut self, level: usize, depth: usize) -> Result<(), String> {
        const LEVELS: [&[(&str, Two)]; 3] = [
            &[("<", Two::Less), (">", Two::More), ("<=", Two::LessEq), (">=", Two::MoreEq)],
            &[("+", Two::Add), ("-", Two::Sub)],
            &[("*", Two::Mul), ("/", Two::Div)],
        ];
        if level == LEVELS.len() {
            return self.value(depth);
        }
        self.sum(level + 1, depth)?;
        while let Some(&(_, op)) = LEVELS[level].iter().find(|(s, _)| self.is(s)) {
            self.at += 1;
            self.sum(level + 1, depth)?;
            self.push(Op::Two(op))?;
        }
        Ok(())
    }

    fn value(&mut self, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("the formula is nested too deep".into());
        }
        let Some(t) = self.tokens.get(self.at).cloned() else { return Err("the formula ends too soon".into()) };
        self.at += 1;
        match t {
            Token::Number(n) => self.push(Op::Number(n)),
            Token::Sign("-") => {
                self.value(depth + 1)?;
                self.push(Op::One(One::Neg))
            }
            Token::Sign("(") => {
                self.sum(0, depth + 1)?;
                self.need(")")
            }
            Token::Name(n) if self.is("(") => {
                self.at += 1;
                let Some((_, call)) = CALLS.iter().find(|(c, _)| *c == n && n != "pi") else { return Err(format!("there is no \"{n}(...)\"")) };
                let (op, want) = match *call {
                    Call::One(o) => (Op::One(o), 1),
                    Call::Two(o) => (Op::Two(o), 2),
                    Call::Three(o) => (Op::Three(o), 3),
                };
                let mut got = 0;
                while !self.is(")") {
                    if got > 0 {
                        self.need(",")?;
                    }
                    self.sum(0, depth + 1)?;
                    got += 1;
                    if got > want {
                        break;
                    }
                }
                if got != want {
                    return Err(format!("\"{n}\" takes {want} value{}", if want == 1 { "" } else { "s" }));
                }
                self.at += 1;
                self.push(op)
            }
            Token::Name(n) => {
                if let Some(i) = self.lets.iter().position(|l| *l == n) {
                    self.push(Op::Let(i as u8))
                } else if let Some(i) = self.names.iter().position(|l| *l == n) {
                    self.push(Op::Input(i as u8))
                } else if n == "pi" {
                    self.push(Op::Number(std::f32::consts::PI))
                } else {
                    Err(format!("\"{n}\" isn't a name this effect knows"))
                }
            }
            t => Err(format!("a value was expected, not {}", show(&t))),
        }
    }
}

fn show(t: &Token) -> String {
    match t {
        Token::Number(n) => format!("\"{n}\""),
        Token::Name(n) => format!("\"{n}\""),
        Token::Sign(s) => format!("\"{s}\""),
    }
}

/// Formulas ready to run.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    ops: Vec<Op>,
    inputs: usize,
    outputs: usize,
}

/// `lets` in order, then `outputs`; `names` are the inputs, in slot order.
pub fn compile(names: &[&str], lets: &[(String, String)], outputs: &[&str]) -> Result<Program, String> {
    if lets.len() > MAX_LETS {
        return Err(format!("too many \"let\" lines: at most {MAX_LETS}"));
    }
    let mut ops = Vec::new();
    let mut known: Vec<String> = Vec::new();
    let mut add = |known: &[String], text: &str, end: Op| -> Result<(), String> {
        let mut p = Parser { tokens: tokens(text)?, at: 0, names, lets: known, ops: &mut ops, stack: 0 };
        p.sum(0, 0)?;
        if let Some(t) = p.tokens.get(p.at) {
            return Err(format!("{} wasn't expected there", show(t)));
        }
        p.push(end)
    };
    for (i, (name, text)) in lets.iter().enumerate() {
        if !is_name(name) || is_taken(name) || names.contains(&name.as_str()) || known.contains(name) {
            return Err(format!("\"{name}\" can't be used as a name"));
        }
        add(&known, text, Op::KeepLet(i as u8)).map_err(|e| format!("in \"{name}\": {e}"))?;
        known.push(name.clone());
    }
    for (i, text) in outputs.iter().enumerate() {
        add(&known, text, Op::Output(i as u8))?;
    }
    Ok(Program { ops, inputs: names.len(), outputs: outputs.len() })
}

/// An impossible sum (a divide by zero and the like) counts as nothing.
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

impl Program {
    pub fn steps(&self) -> usize {
        self.ops.len()
    }

    /// One light. `inputs` in `names` order; writes one number per output.
    pub fn run(&self, inputs: &[f32], out: &mut [f32]) {
        assert!(inputs.len() >= self.inputs && out.len() >= self.outputs);
        let mut st = [0.0f32; MAX_STACK];
        let mut lets = [0.0f32; MAX_LETS];
        let mut n = 0;
        for op in &self.ops {
            match *op {
                Op::Number(k) => {
                    st[n] = k;
                    n += 1;
                }
                Op::Input(i) => {
                    st[n] = inputs[i as usize];
                    n += 1;
                }
                Op::Let(i) => {
                    st[n] = lets[i as usize];
                    n += 1;
                }
                Op::One(o) => st[n - 1] = o.of(st[n - 1]),
                Op::Two(o) => {
                    st[n - 2] = o.of(st[n - 2], st[n - 1]);
                    n -= 1;
                }
                Op::Three(o) => {
                    st[n - 3] = o.of(st[n - 3], st[n - 2], st[n - 1]);
                    n -= 2;
                }
                Op::KeepLet(i) => {
                    n -= 1;
                    lets[i as usize] = st[n];
                }
                Op::Output(i) => {
                    n -= 1;
                    out[i as usize] = finite(st[n]);
                }
            }
        }
    }

    /// `BLOCK` lights at once: the canvas path, about twice as fast.
    pub fn run_block(&self, inputs: &[[f32; BLOCK]], out: &mut [[f32; BLOCK]]) {
        assert!(inputs.len() >= self.inputs && out.len() >= self.outputs);
        let mut st = [[0.0f32; BLOCK]; MAX_STACK];
        let mut lets = [[0.0f32; BLOCK]; MAX_LETS];
        let mut n = 0;
        for op in &self.ops {
            match *op {
                Op::Number(k) => {
                    st[n] = [k; BLOCK];
                    n += 1;
                }
                Op::Input(i) => {
                    st[n] = inputs[i as usize];
                    n += 1;
                }
                Op::Let(i) => {
                    st[n] = lets[i as usize];
                    n += 1;
                }
                Op::One(o) => {
                    let a = &mut st[n - 1];
                    // The choice is made once, outside the loop, so each loop is one simple sum.
                    macro_rules! each { ($($k:ident)*) => { match o { $(One::$k => for x in a.iter_mut() { *x = One::$k.of(*x) },)* } } }
                    each!(Neg Sin Cos Abs Floor Fract Sqrt Exp);
                }
                Op::Two(o) => {
                    let (l, r) = st.split_at_mut(n - 1);
                    let (a, b) = (&mut l[n - 2], &r[0]);
                    macro_rules! each { ($($k:ident)*) => { match o { $(Two::$k => for (x, y) in a.iter_mut().zip(b) { *x = Two::$k.of(*x, *y) },)* } } }
                    each!(Add Sub Mul Div Less More LessEq MoreEq Min Max Step Pow Atan2 Len Mod Rand Noise);
                    n -= 1;
                }
                Op::Three(o) => {
                    let (l, r) = st.split_at_mut(n - 2);
                    let a = &mut l[n - 3];
                    macro_rules! each { ($($k:ident)*) => { match o { $(Three::$k => for i in 0..BLOCK { a[i] = Three::$k.of(a[i], r[0][i], r[1][i]) },)* } } }
                    each!(Clamp Mix Smooth If);
                    n -= 2;
                }
                Op::KeepLet(i) => {
                    n -= 1;
                    lets[i as usize] = st[n];
                }
                Op::Output(i) => {
                    n -= 1;
                    for (o, x) in out[i as usize].iter_mut().zip(&st[n]) {
                        *o = finite(*x);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(f: &str) -> f32 {
        let mut out = [9.0];
        compile(&[], &[], &[f]).unwrap().run(&[], &mut out);
        out[0]
    }
    fn err(f: &str) -> String {
        compile(&[], &[], &[f]).unwrap_err()
    }

    #[test]
    fn sums_follow_the_usual_order() {
        assert_eq!(eval("1 + 2 * 3 - 4 / 2"), 5.0);
        assert_eq!(eval("-(1 + 2) * 2"), -6.0);
        assert_eq!(eval("8 - 3 - 2"), 3.0);
        assert_eq!(eval("1 + 1 < 3"), 1.0);
    }

    #[test]
    fn if_and_comparisons() {
        assert_eq!(eval("if(2 > 1, 7, 9)"), 7.0);
        assert_eq!(eval("3 <= 2"), 0.0);
    }

    #[test]
    fn impossible_sums_are_zero() {
        for f in ["1 / 0", "sqrt(0 - 1)", "exp(1000)", "0 / 0", "smooth(1, 1, 1)"] {
            assert_eq!(eval(f), 0.0, "{f}");
        }
        assert_eq!(eval("clamp(5, 3, 1)"), 1.0); // limits the wrong way round: no panic
    }

    #[test]
    fn mistakes_are_named() {
        assert!(err("sin(q)").contains("\"q\""));
        assert!(err("sin(1, 2)").contains("sin"));
        assert!(err("min(1)").contains("min"));
        assert!(err("open(1)").contains("open"));
        assert!(err("1 +").contains("ends too soon"));
        assert!(err("").contains("ends too soon"));
        assert!(err("1 2").contains("\"2\""));
        assert!(err("1 + é").contains('é'));
        assert!(err("1.2.3").contains("number"));
        assert!(!err(&"(".repeat(5000)).is_empty()); // no stack overflow
        assert!(!err(&"-".repeat(5000)).is_empty());
    }

    #[test]
    fn too_long_is_refused() {
        assert!(err(&vec!["1"; 200].join("+")).contains("too long"));
    }

    #[test]
    fn lets_build_on_each_other_and_keep_their_own_names() {
        let l = |a: &str, b: &str| (a.to_string(), b.to_string());
        let p = compile(&["u"], &[l("a", "u * 2"), l("b", "a + 1")], &["b * a", "u"]).unwrap();
        let mut out = [0.0; 2];
        p.run(&[3.0], &mut out);
        assert_eq!(out, [42.0, 3.0]);
        for bad in ["u", "sin", "pi", "A", "a b", ""] {
            assert!(compile(&["u"], &[l(bad, "1")], &["1"]).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_block_matches_one_at_a_time() {
        let f = "sin(u*9)+cos(v)+abs(u-v)+floor(u*7)+fract(v*5)+sqrt(u)+exp(-v)+min(u,v)+max(u,v)+clamp(u,0.2,0.8)\
                 +mix(u,v,0.3)+step(0.5,u)+smooth(0.2,0.7,v)+pow(u,1.5)+atan2(v,u)+len(u,v)+mod(u*9,2)+rand(u*50,v*50)\
                 +noise(u*8,v*8)+if(u>=v,1,2)+(u<v)+(u<=v)-u/(v+1)";
        let p = compile(&["u", "v"], &[("w".into(), "u * v".into())], &[f, "w"]).unwrap();
        let mut ins = [[0.0; BLOCK]; 2];
        for i in 0..BLOCK {
            ins[0][i] = i as f32 / 63.0;
            ins[1][i] = ((i * 37) % 64) as f32 / 40.0;
        }
        let mut block = [[0.0; BLOCK]; 2];
        p.run_block(&ins, &mut block);
        for i in 0..BLOCK {
            let mut one = [0.0; 2];
            p.run(&[ins[0][i], ins[1][i]], &mut one);
            assert_eq!(one, [block[0][i], block[1][i]], "light {i}");
        }
    }

    #[test]
    fn noise_is_smooth_and_stays_in_range() {
        let mut last = noise(-3.0, 0.5);
        for i in 1..2000 {
            let n = noise(-3.0 + i as f32 * 0.01, 0.5);
            assert!((0.0..=1.0).contains(&n) && (n - last).abs() < 0.03);
            last = n;
        }
    }
}
