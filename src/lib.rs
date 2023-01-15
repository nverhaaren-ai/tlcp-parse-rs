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
            .map(|x| *x)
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
    #[test]
    fn simple_parse() {
        let result: Expr = Parser::new()
            .parse("(ifz (++ 0) (SOME ()) (NONE Unit))")
            .unwrap();
        let t = result.compute_type().unwrap().unwrap();
        println!("{t}");
        assert_eq!(t, TypeExpr::Option(Box::new(TypeExpr::Unit)));
        let v = (*result.evaluate()).clone();
        println!("{v}");
        match v {
            Value::Option(None) => (),
            _ => panic!("Unexpected value {v:?}"),
        }
    }

    #[test]
    fn parse_bindings() {
        let result: Expr = Parser::new()
            .parse("[and: ((Option Unit) -> ((Option Unit) -> (Option Unit))) <-
                     {a: (Option Unit) . (| ($ (? a) {b: (Option Unit) . b}) {b: (Option Unit) . (NONE Unit)})}
                    [not: ((Option Unit) -> (Option Unit)) <-
                     {x: (Option Unit) . (| ($ (? x) (NONE Unit)) (SOME ()))}
                    [or: ((Option Unit) -> ((Option Unit) -> (Option Unit))) <-
                     {a: (Option Unit) . {b: (Option Unit) . (not ((and (not a)) (not b)))}}
                    ((or (SOME ())) (NONE Unit))
                    ]]]
                   ")
            .unwrap();
        let t = result.compute_type().unwrap().unwrap();
        println!("{t}");
        assert_eq!(t, TypeExpr::Option(Box::new(TypeExpr::Unit)));
        let v = (*result.evaluate()).clone();
        println!("{v}");
        assert!(match &v {
            Value::Option(Some(bx)) => match bx.as_ref() {Value::Unit => true, _ => false},
            _ => false,
        }, "Unexpected value {v:?}")
    }
    // use super::*;

    // #[test]
    // fn it_works() {
    //     let result = add(2, 2);
    //     assert_eq!(result, 4);
    // }
}
