use std::{env, error, fs};
use std::fmt::{Display, Formatter};
use anyhow::{anyhow, Error, Result};
use tlcp::{TypeExpr, Parser};

fn process_args() -> Result<String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        return Err(anyhow!("Expected exactly one arg").into())
    }
    let path = args.last().unwrap();
    Ok(fs::read_to_string(path)?)
}

#[derive(Debug)]
struct ParseError(String);

impl ParseError {
    fn reduce(other: impl error::Error) -> Self {
        Self(other.to_string())
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.as_str())
    }
}

impl error::Error for ParseError {}

fn parse_and_check_types(s: String) -> Result<Option<TypeExpr>> {
    let expr = Parser::new()
        .parse(s.as_str())
        .map_err(ParseError::reduce)?;
    Ok(expr.compute_type()?)
}

fn usage() {
    eprintln!("Usage: tlcp-check PATH [ARG]");
}

fn main() -> Result<()> {
    let result = process_args()
        .and_then(parse_and_check_types);
    match &result {
        Ok(Some(t)) => println!("{t}"),
        Ok(None) => println!("<exception type>"),
        Err(err) => {
            if err.is::<Error>() { usage() }
            eprintln!("{}", err.to_string());
        }
    };
    result.map(|_| ())
}
