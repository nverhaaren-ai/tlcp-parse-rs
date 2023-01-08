use std::borrow::Cow;
use std::collections::HashSet;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::rc::Rc;
use itertools::Itertools;

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum TypeExpr {
    Nat,
    Option(Box<TypeExpr>),
    Ref(Box<TypeExpr>),
    Unit,
    Unary{input: Box<TypeExpr>, output: Box<TypeExpr>},  // (input -> output)
}

#[derive(Eq, PartialEq, Clone, Debug, Hash)]
pub struct Identifier(pub String);

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum Expr {
    Identifier(Identifier),

    Zero,
    Unit, // ()
    Some(Box<ParseResult>), // SOME
    None(Box<TypeExpr>), // NONE
    Ref(Box<ParseResult>), // ref
    Exception, // :-/

    Increment(Box<ParseResult>), // ++
    Decrement(Box<ParseResult>), // --
    UnwrapOption(Box<ParseResult>), // ?
    ReadRef(Box<ParseResult>), // !
    WriteRef{ref_: Box<ParseResult>, value: Box<ParseResult>}, // (:= ref_ value)
    Catch{try_: Box<ParseResult>, catch: Box<ParseResult>},  // (| try_ except)

    Ifz{cond: Box<ParseResult>, then: Box<ParseResult>, else_: Box<ParseResult>},  // (ifz conf then else_)
    // [var: type_ <- value result]
    Let{var: Identifier, type_: Box<TypeExpr>, value: Box<ParseResult>, result: Box<ParseResult>},
    // {var: type_ . result}
    Unary{var: Identifier, type_: Box<TypeExpr>, result: Box<ParseResult>},
    Multi(Vec<ParseResult>),  // ($ ...)

    Apply{func: Box<ParseResult>, arg: Box<ParseResult>},  // (func arg)
}

pub type UnboundIdentifiers = HashSet<Identifier>;

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct ParseResult {
    pub(crate) expr: Expr,
    // It might be possible to do something using pins and cows, but not sure if its would be worth
    // it.
    pub(crate) unbound: Rc<UnboundIdentifiers>,
}

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum ExpectedType {
    Exact(TypeExpr),
    Description(&'static str),
}

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum TypeError {
    UndefinedIdentifier(Identifier),
    RedefinedIdentifier(Identifier),
    TypeMismatch{expected: ExpectedType, actual: TypeExpr},
}

impl ParseResult {
    pub(crate) fn new(expr: Expr, unbound: Rc<UnboundIdentifiers>) -> Self {
        ParseResult {expr, unbound}
    }

    pub(crate) fn new_leaf(expr: Expr) -> Self {
        Self::new(expr, UnboundIdentifiers::new().into())
    }

    pub(crate) fn unbound_union(left: Rc<UnboundIdentifiers>, right: Rc<UnboundIdentifiers>)
            -> Rc<UnboundIdentifiers> {
        // These methods contain a double check since we don't want to clone to get a mutable
        // reference until needed, not sure about the best way to avoid that.
        if right.len() > left.len() {
            return Self::unbound_union(right, left)
        }
        if right.is_empty() {
            return left;
        }
        let mut result = Cow::Borrowed(left.as_ref());
        for id in right.iter() {
            if !left.contains(id) {
                result.to_mut().insert(id.clone());
            }
        };
        match result {
            Cow::Borrowed(_) => left,
            Cow::Owned(owned) => Rc::new(owned),
        }
    }

    pub(crate) fn drop_bound(mut ids: Rc<UnboundIdentifiers>, id: &Identifier)
            -> Rc<UnboundIdentifiers> {
        if ids.contains(id) {
            Rc::make_mut(&mut ids).remove(id);
        };
        ids
    }

    pub(crate) fn into_wrap(self: Box<Self>, f: impl FnOnce(Box<Self>) -> Expr) -> Box<Self> {
        let unbound = self.unbound.clone();
        Box::new(Self::new(f(self), unbound))
    }
}

impl Display for Identifier {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Display for TypeExpr {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Nat => write!(f, "Nat"),
            Self::Option(inner) => write!(f, "(Option {inner})"),
            Self::Ref(inner) => write!(f, "(Ref {inner})"),
            Self::Unit => write!(f, "Unit"),
            Self::Unary {input, output} => write!(f, "({input} -> {output})"),
        }
    }
}

impl Display for Expr {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Identifier(id) => write!(f, "{id}"),

            Self::Zero => write!(f, "0"),
            Self::Unit => write!(f, "()"),
            Self::Some(expr) => write!(f, "(SOME {expr})"),
            Self::None(t_expr) => write!(f, "(NONE {t_expr})"),
            Self::Ref(expr) => write!(f, "(ref {expr})"),
            Self::Exception => write!(f, ":-/"),

            Self::Increment(expr) => write!(f, "(++ {expr})"),
            Self::Decrement(expr) => write!(f, "(-- {expr})"),
            Self::UnwrapOption(expr) => write!(f, "(? {expr})"),
            Self::ReadRef(expr) => write!(f, "(! {expr})"),
            Self::WriteRef {ref_, value} => write!(f, "(:= {ref_} {value})"),
            Self::Catch {try_, catch} => write!(f, "(| {try_} {catch}"),

            Self::Ifz {cond, then, else_} => write!(
                f, "(ifz {cond} {then} {else_})"),
            Self::Let {var, type_, value, result} =>
                write!(f, "[{var}: {type_} <- {value} {result}]"),
            Self::Unary {var, type_, result} => write!(
                f, "{{{var}: {type_} . {result}}}"),
            Self::Multi(exprs) => write!(f, "($ {})", exprs.iter().join(" ")),

            Self::Apply {func, arg} => write!(f, "({func} {arg})"),
        }
    }
}

impl Display for ParseResult {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.expr.fmt(f)
    }
}

impl Display for TypeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UndefinedIdentifier(id) => write!(
                f, "type error: undefined identifier \"{id}\""),
            Self::RedefinedIdentifier(id) => write!(
                f, "type error: redefinition of identifier \"{id}\""),
            Self::TypeMismatch {expected: ExpectedType::Exact(exact), actual} => write!(
                f, "type error: expected {exact}, found {actual}"),
            Self::TypeMismatch {expected: ExpectedType::Description(desc), actual} => write!(
                f, "type error: expected a {desc}, found {actual}"),
        }
    }
}

impl Error for TypeError {}

mod type_check {
    use std::collections::hash_map::Entry;
    use std::collections::HashMap;
    use super::*;
    use TypeError::*;

    // None indicates 'exception type' - i.e. exceptions prevent the type from being knowable
    pub type TypeCheckResult = Result<Option<TypeExpr>, TypeError>;
    type Bindings = HashMap<Identifier, TypeExpr>;

    impl ParseResult {
        pub fn compute_type(&self) -> TypeCheckResult {
            let mut bindings = Bindings::new();
            self.compute_type_impl(&mut bindings)
        }

        fn unify(left: Option<TypeExpr>, right: Option<TypeExpr>) -> TypeCheckResult {
            match (left, right) {
                (None, None) => Ok(None),
                (Some(x), None) | (None, Some(x)) => Ok(Some(x)),
                (Some(left_t), Some(right_t)) => if left_t == right_t {
                    Ok(Some(left_t))
                } else {
                    Err(TypeMismatch {expected: ExpectedType::Exact(left_t), actual: right_t})
                }
            }
        }

        fn compute_type_impl(&self, bindings: &mut Bindings) -> TypeCheckResult {
            match &self.expr {
                Expr::Identifier(ident) => Ok(Some(
                    bindings
                        .get(&ident)
                        .ok_or(UndefinedIdentifier(ident.clone()))?
                        .clone()
                )),

                Expr::Zero => Ok(Some(TypeExpr::Nat)),
                Expr::Unit => Ok(Some(TypeExpr::Unit)),
                Expr::Some(inner ) => inner
                    .compute_type_impl(bindings).map(|x| x.map(|inner_t|
                        TypeExpr::Option(Box::new(inner_t))
                )),
                Expr::None(inner_t) => Ok(Some(TypeExpr::Option(Box::clone(inner_t)))),
                Expr::Ref(inner) => inner
                    .compute_type_impl(bindings).map(|x| x.map(|inner_t|
                        TypeExpr::Ref(Box::new(inner_t))
                )),
                Expr::Exception => Ok(None),

                Expr::Increment(inner) | Expr::Decrement(inner) => inner
                    .compute_type_impl(bindings).and_then(|maybe_inner_t|
                        match maybe_inner_t {
                            None => Ok(Some(TypeExpr::Nat)),
                            Some(TypeExpr::Nat) => Ok(Some(TypeExpr::Nat)),
                            Some(other) => Err(TypeMismatch {
                                expected: ExpectedType::Exact(TypeExpr::Nat), actual: other.clone()
                            }),
                        }
                ),
                Expr::UnwrapOption(inner) => inner
                    .compute_type_impl(bindings).and_then(|maybe_inner_t|
                        match maybe_inner_t {
                            None => Ok(None),
                            Some(TypeExpr::Option(wrapped)) => Ok(Some(*wrapped)),
                            Some(other) => Err(TypeMismatch {
                                expected: ExpectedType::Description("Option"), actual: other.clone()
                            }),
                        }
                ),
                Expr::ReadRef(inner) => inner
                    .compute_type_impl(bindings).and_then(|maybe_inner_t|
                    match maybe_inner_t {
                        None => Ok(None),
                        Some(TypeExpr::Ref(wrapped)) => Ok(Some(*wrapped)),
                        Some(other) => Err(TypeMismatch {
                            expected: ExpectedType::Description("Ref"), actual: other.clone()
                        }),
                    }
                ),
                Expr::WriteRef {ref_, value} => {
                    let maybe_ref_t = ref_.compute_type_impl(bindings)?;
                    let maybe_value_t = value.compute_type_impl(bindings)?;
                    match maybe_ref_t {
                        None => match maybe_value_t {
                            None => Ok(None),
                            Some(value_t) => Ok(Some(TypeExpr::Ref(Box::new(value_t)))),
                        },
                        Some(ref_t) => {
                            let ref_inner_t = match &ref_t {
                                TypeExpr::Ref(x) => x,
                                _ => return Err(TypeMismatch {
                                    expected: ExpectedType::Description("Ref"),
                                    actual: ref_t,
                                }),
                            };
                            match maybe_value_t {
                                None => Ok(Some(ref_t)),
                                Some(value_t) => {
                                    if ref_inner_t.as_ref() != &value_t {
                                        Err(TypeMismatch {
                                            expected: ExpectedType::Exact(*ref_inner_t.clone()),
                                            actual: value_t,
                                        })
                                    } else {
                                        Ok(Some(ref_t))
                                    }
                                }
                            }
                        }
                    }
                },
                Expr::Catch {try_, catch} => {
                    let maybe_try_t = try_.compute_type_impl(bindings)?;
                    let maybe_catch_t = catch.compute_type_impl(bindings)?;
                    Self::unify(maybe_try_t, maybe_catch_t)
                }

                Expr::Ifz {cond, then, else_} => {
                    let maybe_cond_t = cond.compute_type_impl(bindings)?;
                    match maybe_cond_t {
                        Some(TypeExpr::Nat) => (),
                        Some(cond_t) => return Err(TypeMismatch {
                            expected: ExpectedType::Exact(TypeExpr::Nat),
                            actual: cond_t,
                        }),
                        _ => (),
                    }
                    Self::unify(then.compute_type_impl(bindings)?,
                                else_.compute_type_impl(bindings)?)
                },
                Expr::Let {var, type_, value, result} => {
                    match value.compute_type_impl(bindings)? {
                        Some(value_t) => if type_.as_ref() != &value_t {
                            return Err(TypeMismatch {
                                expected: ExpectedType::Exact(type_.as_ref().clone()),
                                actual: value_t,
                            })
                        },
                        None => (),
                    }
                    match bindings.entry(var.clone()) {
                        Entry::Occupied(occ) => Err(RedefinedIdentifier(occ.key().clone())),
                        Entry::Vacant(vac) => {
                            vac.insert(*type_.clone());
                            let result_t = result.compute_type_impl(bindings);
                            bindings.remove(&var);
                            result_t
                        }
                    }
                }
                Expr::Unary {var, type_, result} => {
                    match bindings.entry(var.clone()) {
                        Entry::Occupied(occ) => Err(RedefinedIdentifier(occ.key().clone())),
                        Entry::Vacant(vac) => {
                            vac.insert(*type_.clone());
                            let maybe_result_t = result.compute_type_impl(bindings)?;
                            match maybe_result_t {
                                None => {bindings.remove(&var); Ok(None)},
                                Some(result_t) => Ok(Some(TypeExpr::Unary {
                                    input: Box::new(bindings.remove(&var)
                                        .expect("Lost type for {var:?}")),
                                    output: Box::new(result_t),
                                }))
                            }
                        }
                    }
                }
                Expr::Multi(exprs) => {
                    let last = exprs.last().expect("Empty multi should be forbidden by parser");
                    for expr in exprs.iter().take(exprs.len() - 1) {
                        expr.compute_type_impl(bindings)?;
                    }
                    last.compute_type_impl(bindings)
                }

                Expr::Apply {func, arg} => {
                    let maybe_func_t = func.compute_type_impl(bindings)?;
                    let maybe_arg_t = arg.compute_type_impl(bindings)?;
                    // Starting to regret how this blew up - would be good to check that arg matches
                    let Some(func_t) = maybe_func_t else {
                        return Ok(None);
                    };
                    let TypeExpr::Unary {input, output} = func_t else {
                        return Err(TypeMismatch {
                            expected: ExpectedType::Description("function"),
                            actual: func_t,
                        });
                    };
                    if let Some(arg_t) = maybe_arg_t {
                        if &arg_t != input.as_ref() {
                            return Err(TypeMismatch {
                                expected: ExpectedType::Exact(*input),
                                actual: arg_t,
                            });
                        }
                    }
                    Ok(Some(*output))
                }
            }
        }
    }
}
