extern crate core;

mod ast;
mod value;
#[allow(dead_code)]
mod lexer;
mod common;
mod parser;

#[macro_use] extern crate lalrpop_util;

lalrpop_mod!(expr_parser);

use std::borrow::{Borrow, Cow};
use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use crate::ast::Expr;
use crate::parser::Lines;
use crate::value::Bindings;

pub struct Parser(expr_parser::ExprParser);

impl Parser {
    pub fn new() -> Self {
        Self(expr_parser::ExprParser::new())
    }

    pub fn parse<'input>(&self, input: &'input str)
                         -> Result<ParsedExpr, impl Error + 'input> {
        let lines = Lines::for_str(input);
        self.0.parse(input.borrow())
            .map(|expr| ParsedExpr(expr))
            .map_err(|e| e.map_location(|loc| lines.convert_loc(loc)))
    }
}

#[derive(Eq, PartialEq, Clone, Debug, Hash, Ord, PartialOrd)]
pub struct Identifier(String);

impl Identifier {
    #[inline]
    pub fn name(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum ExpectedType {
    Exact(TypeExpr),
    Description(Cow<'static, str>),
}

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum TypeError {
    UndefinedIdentifier(Identifier),
    RedefinedIdentifier(Identifier),
    TypeMismatch{expected: ExpectedType, actual: TypeExpr},
}

// None indicates 'exception type' - i.e. exceptions prevent the type from being knowable
pub type TypeCheckResult = Result<Option<TypeExpr>, TypeError>;

pub struct ParsedExpr(Expr);

fn unwrap_or_clone<T: Clone>(rc: Rc<T>) -> T {
    Rc::try_unwrap(rc).unwrap_or_else(|rc| rc.as_ref().clone())
}

impl ParsedExpr {
    pub fn compute_type(&self) -> TypeCheckResult {
        self.0.compute_type()
    }

    pub fn evaluate(&self) -> Value {
        let mut bindings = Bindings::new();
        bindings.insert(Identifier("#arg".into()), Value::Option(None).into());
        unwrap_or_clone(self.0.evaluate_impl(&mut bindings))
    }

    pub fn evaluate_arg(&self, arg: u64) -> Value {
        let mut bindings = Bindings::new();
        bindings.insert(Identifier("#arg".into()), Value::Option(Some(Value::Nat(arg).into())).into());
        unwrap_or_clone(self.0.evaluate_impl(&mut bindings))
    }
}

#[derive(Debug, Clone)]
pub struct Unary<'expr> {
    var: &'expr Identifier,
    expr: &'expr Expr,
    bindings: Bindings<'expr>,
}

#[derive(Debug, Clone, Default)]
pub enum Value<'expr> {
    Nat(u64),
    Option(Option<Box<Value<'expr>>>),
    Ref(Rc<RefCell<Value<'expr>>>),
    #[default]
    Unit,
    Unary(Unary<'expr>),
    Exception,
}

impl<'expr> Value<'expr> {
    #[inline]
    pub fn is_exception(&self) -> bool {
        match self {
            Self::Exception => true,
            _ => false,
        }
    }
}

#[derive(Eq, PartialEq, Clone, Debug, Hash)]
pub enum TypeExpr {
    Nat,
    Option(Box<TypeExpr>),
    Ref(Box<TypeExpr>),
    Unit,
    Unary{input: Box<TypeExpr>, output: Box<TypeExpr>},  // (input -> output)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn basic_framework(input: &str, expected_type: Option<TypeExpr>,
                 value_matcher: impl FnOnce(&Value) -> bool, print: bool) {
        let result = Parser::new().parse(input).unwrap();
        let t = result.compute_type().unwrap();
        if print {
            match &t {
                Some(t) => println!("{t}"),
                None => println!("-Exception Type-"),
            }
        }
        assert_eq!(t, expected_type);
        let v = result.evaluate();
        if print {
            println!("{v}");
        }
        assert!(value_matcher(&v), "Unexpected value {v:?}");
    }

    #[test]
    fn simple_parse() {
        basic_framework(
            "(ifz (++ 0) (SOME ()) (NONE Unit))",
            Some(TypeExpr::Option(Box::new(TypeExpr::Unit))),
            |v| match v {
                Value::Option(None) => true,
                _ => false,
            },
            false
        );
    }

    #[test]
    fn parse_bindings() {
        basic_framework(
            "[and: ((Option Unit) -> ((Option Unit) -> (Option Unit))) <-
                 {a: (Option Unit) . (| ($ (? a) {b: (Option Unit) . b}) {b: (Option Unit) . (NONE Unit)})}
                [not: ((Option Unit) -> (Option Unit)) <-
                 {x: (Option Unit) . (| ($ (? x) (NONE Unit)) (SOME ()))}
                [or: ((Option Unit) -> ((Option Unit) -> (Option Unit))) <-
                 {a: (Option Unit) . {b: (Option Unit) . (not ((and (not a)) (not b)))}}
                ((or (SOME ())) (NONE Unit))
              ]]]",
            Some(TypeExpr::Option(Box::new(TypeExpr::Unit))),
            |v| match v {
                Value::Option(Some(bx)) => match bx.as_ref() {Value::Unit => true, _ => false},
                _ => false,
            },
            false
        );
    }

    #[test]
    fn exception_ops() {
        // When we have a sequence of ops it's tempting to allow an exception to short circuit,
        // but make sure that we don't include a catch.
        basic_framework(
            "(| (++ :-/) 0)",
            Some(TypeExpr::Nat),
            |v| match v {
                Value::Nat(0) => true,
                _ => false,
            },
            true
        )
    }

    #[test]
    fn type_of_catch_with_bindings() {
        basic_framework(
            "[a: Nat <- 0 (| 0 a)]",
            Some(TypeExpr::Nat),
            |v| match v {
                Value::Nat(0) => true,
                _ => false,
            },
            false
        )
    }
    // use super::*;

    // #[test]
    // fn it_works() {
    //     let result = add(2, 2);
    //     assert_eq!(result, 4);
    // }
}
