extern crate core;

pub mod ast;
pub mod value;

#[macro_use] extern crate lalrpop_util;

lalrpop_mod!(pub parser);

use logos::Logos;

#[derive(Logos, Debug, PartialEq)]
enum Token {
    // Bound expression
    #[token("(")]
    OpenParen,
    #[token(")")]
    CloseParen,
    // Bound let
    #[token("[")]
    OpenBracket,
    #[token("]")]
    // Bound function def
    CloseBracket,
    #[token("{")]
    OpenBrace,
    #[token("}")]
    CloseBrace,

    // Let
    #[token("<-")]
    LeftArrow,
    // Annotate let type
    #[token(":")]
    Colon,
    // Introduce function body
    #[token(".")]
    Period,
    // Return type
    #[token("->")]
    RightArrow,

    // Execute multiple, return last
    #[token("$")]
    Dollar,
    // Write into cell
    #[token(":=")]
    Store,
    // Read from cell
    #[token("!")]
    Exclamation,
    // Unwrap option (throws)
    #[token("?")]
    Question,
    // Exception
    #[token(":-/")]
    Exception,
    // try/catch
    #[token("|")]
    Pipe,
    // Return n + 1
    #[token("++")]
    Successor,
    // Return n - 1, bounded by 0
    #[token("--")]
    Predecessor,

    // Types: reference, natural number, option, unit
    #[token("Ref")]
    RefType,
    #[token("Nat")]
    NatType,
    #[token("Option")]
    OptionType,
    #[token("Unit")]
    UnitType,

    // Create reference
    #[token("ref")]
    RefKey,
    // Test if nat is zero
    #[token("ifz")]
    IfzKey,

    // Value literals
    #[token("SOME")]
    SomeValue,
    #[token("NONE")]
    NoneValue,
    #[token("0")]
    Zero,

    // Identifier
    #[regex("[a-zA-Z_][a-zA-Z0-9_]*")]
    Identifier,

    #[error]
    // Ignore whitespace
    #[regex(r"[ \t\n\r\f]+", logos::skip)]
    Error,
}

#[cfg(test)]
mod tests {
    use crate::ast::{Expr, TypeExpr};
    use crate::value::Value;
    use super::*;
    #[test]
    fn simple_parse() {
        let expr: Expr = *parser::ExprParser::new()
            .parse("(ifz (++ 0) (SOME ()) (NONE Unit))")
            .unwrap();
        let t = expr.compute_type().unwrap().unwrap();
        println!("{t}");
        assert_eq!(t, TypeExpr::Option(Box::new(TypeExpr::Unit)));
        let v = (*expr.evaluate()).clone();
        println!("{v}");
        match v {
            Value::Option(None) => (),
            _ => panic!("Unexpected value {v:?}"),
        }
    }
    // use super::*;

    // #[test]
    // fn it_works() {
    //     let result = add(2, 2);
    //     assert_eq!(result, 4);
    // }
}
