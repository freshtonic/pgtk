//! Programs in a small language. Each variable is in scope, and each expression has the type that
//! its place needs. So each program compiles, and there is nothing to throw away.
//!
//! The context holds three things that most generators of code need: what is in scope, the type
//! that is wanted here, and a depth limit.

use plausible::{Plausible, Result, Unstructured, UnstructuredExt};
use std::fmt::{self, Display, Formatter};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    Int,
    Bool,
}

struct Scope {
    variables: Vec<(String, Ty)>,
    want: Ty,
    depth: u32,
}

impl Scope {
    /// Generates an expression of type `ty`, one level deeper.
    fn expr(&mut self, u: &mut Unstructured, ty: Ty) -> Result<Box<Expr>> {
        let outer = std::mem::replace(&mut self.want, ty);
        self.depth -= 1;
        let expr = u.arbitrary_in(self);
        self.depth += 1;
        self.want = outer;
        expr
    }

    fn candidates(&self) -> impl Iterator<Item = &str> {
        self.variables.iter().filter(|(_, ty)| *ty == self.want).map(|(name, _)| name.as_str())
    }

    fn wants(&self, ty: Ty) -> bool {
        self.depth > 0 && self.want == ty
    }
}

#[derive(Plausible)]
#[plausible(context = Scope)]
enum Expr {
    // A leaf comes first: it is the choice when the bytes run out.
    #[plausible(when = |cx| cx.want == Ty::Int)]
    Int(u8),
    #[plausible(when = |cx| cx.want == Ty::Bool)]
    Bool(bool),
    #[plausible(when = |cx| cx.candidates().next().is_some())]
    Variable(#[plausible(with = variable)] String),
    #[plausible(when = |cx| cx.wants(Ty::Int))]
    Add(#[plausible(with = int)] Box<Expr>, #[plausible(with = int)] Box<Expr>),
    #[plausible(when = |cx| cx.wants(Ty::Bool))]
    Less(#[plausible(with = int)] Box<Expr>, #[plausible(with = int)] Box<Expr>),
    #[plausible(when = |cx| cx.wants(Ty::Bool))]
    Not(#[plausible(with = boolean)] Box<Expr>),
}

fn int(u: &mut Unstructured, cx: &mut Scope) -> Result<Box<Expr>> {
    cx.expr(u, Ty::Int)
}

fn boolean(u: &mut Unstructured, cx: &mut Scope) -> Result<Box<Expr>> {
    cx.expr(u, Ty::Bool)
}

fn variable(u: &mut Unstructured, cx: &mut Scope) -> Result<String> {
    let names: Vec<_> = cx.candidates().collect();
    Ok(u.choose(&names)?.to_string())
}

enum Stmt {
    Let(String, Box<Expr>),
    If(Box<Expr>, Vec<Stmt>),
}

impl<'a> Plausible<'a, Scope> for Stmt {
    fn arbitrary_in(u: &mut Unstructured<'a>, cx: &mut Scope) -> Result<Self> {
        if cx.depth > 1 && u.ratio(1, 3)? {
            let condition = boolean(u, cx)?;
            // The variables of the block end with the block.
            let outer = cx.variables.len();
            cx.depth -= 1;
            let body = u.arbitrary_in(cx);
            cx.depth += 1;
            cx.variables.truncate(outer);
            Ok(Stmt::If(condition, body?))
        } else {
            let ty = if u.arbitrary()? { Ty::Int } else { Ty::Bool };
            let value = cx.expr(u, ty)?;
            // The variable is in scope only after its own value.
            let name = format!("v{}", cx.variables.len());
            cx.variables.push((name.clone(), ty));
            Ok(Stmt::Let(name, value))
        }
    }
}

impl Display for Expr {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            Expr::Int(n) => write!(f, "{n}"),
            Expr::Bool(b) => write!(f, "{b}"),
            Expr::Variable(name) => f.write_str(name),
            Expr::Add(a, b) => write!(f, "({a} + {b})"),
            Expr::Less(a, b) => write!(f, "({a} < {b})"),
            Expr::Not(e) => write!(f, "!{e}"),
        }
    }
}

fn print(block: &[Stmt], indent: usize) {
    for stmt in block {
        match stmt {
            Stmt::Let(name, value) => println!("{:indent$}let {name} = {value};", ""),
            Stmt::If(condition, body) => {
                println!("{:indent$}if {condition} {{", "");
                print(body, indent + 4);
                println!("{:indent$}}}", "");
            }
        }
    }
}

/// Random-looking bytes. A fuzzer gives you these. Change the seed to get other values.
fn bytes(mut seed: u64, len: usize) -> Vec<u8> {
    let next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as u8
    };
    std::iter::repeat_with(next).take(len).collect()
}

fn main() -> Result<()> {
    let bytes = bytes(7, 400);
    let mut u = Unstructured::new(&bytes);
    let mut cx = Scope { variables: vec![], want: Ty::Int, depth: 4 };
    let program: Vec<Stmt> = (0..8).map(|_| u.arbitrary_in(&mut cx)).collect::<Result<_>>()?;
    print(&program, 0);
    Ok(())
}
