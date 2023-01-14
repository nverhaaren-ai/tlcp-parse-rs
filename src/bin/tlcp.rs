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

struct Setup {
    pub program: String,
    pub arg: Option<u64>,
}

fn process_args() -> Result<Setup, Box<dyn Error>> {
    let mut args: Vec<String> = env::args().collect();
    let tlcp_arg: Option<u64> = match args.len() {
        2 => None,
        3 => Some(args.pop().unwrap().parse()?),
        _ => return Err(ArgumentError.into()),
    };
    let path = args.last().unwrap();
    Ok(Setup{program: fs::read_to_string(path)?, arg: tlcp_arg})
}

fn parse_and_check_types(s: Setup) -> Result<(Expr, Option<u64>), Box<dyn Error>> {
    let expr = tlcp::Parser::new()
        .parse(s.program.as_str())
        .map_err(ParseError::reduce)?;
    expr.compute_type()?;
    Ok((expr, s.arg))
}

fn evaluate((expr, arg): (Expr, Option<u64>)) -> String {
    let value = match arg {
        None => expr.evaluate(),
        Some(x) => expr.evaluate_arg(x),
    };
    match Rc::try_unwrap(value).map_err(|x| (*x).clone()) {
        Ok(x) | Err(x) => x.to_string()
    }
}

fn usage() {
    eprintln!("Usage: tlcp PATH [ARG]");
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
