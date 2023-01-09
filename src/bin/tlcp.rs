use std::{env, fs};
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::rc::Rc;
use tlcp::ast::Expr;

#[derive(Debug)]
struct ArgumentError;

impl Display for ArgumentError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("error: expected exactly one argument")
    }
}

impl Error for ArgumentError {}

#[derive(Debug)]
struct ParseError(String);

impl ParseError {
    fn reduce(other: impl Error) -> Self {
        Self(other.to_string())
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.as_str())
    }
}

impl Error for ParseError {}

fn process_args() -> Result<String, Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        return Err(ArgumentError.into());
    }
    let path = args.last().unwrap();
    Ok(fs::read_to_string(path)?)
}

fn parse_and_check_types(s: String) -> Result<Expr, Box<dyn Error>> {
    let expr = tlcp::Parser::new().parse(s.as_str()).map_err(ParseError::reduce)?;
    expr.compute_type()?;
    Ok(expr)
}

fn evaluate(expr: Expr) -> String {
    match Rc::try_unwrap(expr.evaluate()).map_err(|x| (*x).clone()) {
        Ok(x) | Err(x) => x.to_string()
    }
}

fn usage() {
    eprintln!("Usage: tlcp [path]");
}

fn main() -> Result<(), Box<dyn Error>> {
    let result = process_args()
        .and_then(parse_and_check_types)
        .map(evaluate);
    match &result {
        Ok(value) => println!("{value}"),
        Err(err) => {
            if err.is::<ArgumentError>() {
                usage()
            };
            eprintln!("{}", err.to_string());
        }
    };
    result.map(|_| ())
}
