use std::{env, error, fs};
use std::fmt::{Display, Formatter};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use tlcp::{Annotation, Expr, ExprAnnotation, Term};

#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
struct IdAnnotation {
    id: usize,
}

impl Annotation for IdAnnotation {}

impl From<ExprAnnotation> for IdAnnotation {
    fn from(value: ExprAnnotation) -> Self {
        Self { id: value.id }
    }
}

fn reduce_annotations(expr: Expr) -> Term<IdAnnotation> {
    expr.map_annotations(&mut |a| a.into())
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

fn process_args() -> Result<String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        bail!("expected exactly one arg");
    }
    let path = args.last().unwrap();
    Ok(fs::read_to_string(path)?)
}

fn parse_and_serialize(s: String) -> Result<String> {
    let expr = tlcp::Parser::new()
        .parse_internal(s.as_str())
        .map_err(ParseError::reduce)?;
    Ok(ron::ser::to_string_pretty(&reduce_annotations(expr),
                                  ron::ser::PrettyConfig::default())?)
}

fn usage() {
    eprintln!("Usage: tlcp-parse PATH");
}

fn main() -> Result<()> {
    let result = process_args()
        .and_then(parse_and_serialize);
    match &result {
        Ok(s) => println!("{s}"),
        Err(err) => {
            if err.is::<String>() { usage() } // todo: doesn't work
            eprintln!("{}", err.to_string());
        }
    };
    result.map(|_| ())
}
