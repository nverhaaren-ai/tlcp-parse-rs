extern crate core;

pub mod ast;
pub mod value;
#[allow(dead_code)]
mod lexer;
mod common;

#[macro_use] extern crate lalrpop_util;

lalrpop_mod!(parser);

use std::borrow::Borrow;
use std::error::Error;
use std::fmt::{Display, Formatter};
use crate::ast::Expr;

pub struct Parser(parser::ExprParser);

impl Parser {
    pub fn new() -> Self {
        Self(parser::ExprParser::new())
    }

    pub fn parse<'input>(&self, input: &'input str)
            -> Result<Expr, impl Error + 'input> {
        let lines = Lines::for_str(input);
        self.0.parse(input.borrow())
            .map_err(|e| e.map_location(|loc| lines.convert_loc(loc)))
    }
}

#[derive(Copy, Clone, Debug)]
struct Loc(pub usize, pub usize);

impl Display for Loc {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "L{}C{}", self.0, self.1)
    }
}

#[derive(Debug)]
struct Lines(Vec<usize>);

impl Lines {
    pub fn for_str(input: &str) -> Self {
        Self(input.chars().enumerate().filter_map(|(idx, c)| if c == '\n' {
            Some(idx)
        } else {
            None
        }).collect())
    }

    pub fn convert_loc(&self, idx: usize) -> Loc {
        let partition = self.0.partition_point(|line_end| idx > *line_end);
        if partition == 0 {
            Loc(1, idx + 1)
        } else {
            Loc(partition + 1, idx - self.0[partition - 1])
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::{Expr, TypeExpr};
    use crate::value::Value;
    use super::*;
    fn basic_framework(input: &str, expected_type: Option<TypeExpr>,
                 value_matcher: impl FnOnce(&Value) -> bool, print: bool) {
        let result: Expr = Parser::new().parse(input).unwrap();
        let t = result.compute_type().unwrap();
        if print {
            match &t {
                Some(t) => println!("{t}"),
                None => println!("-Exception Type-"),
            }
        }
        assert_eq!(t, expected_type);
        let v = (*result.evaluate()).clone();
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
    // use super::*;

    // #[test]
    // fn it_works() {
    //     let result = add(2, 2);
    //     assert_eq!(result, 4);
    // }
}
