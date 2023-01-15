mod op_sequence;

use std::borrow::Cow;
use std::collections::HashSet;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::rc::Rc;
use itertools::Itertools;
use crate::ast::op_sequence::SimpleOp;

#[derive(Eq, PartialEq, Clone, Debug, Hash)]
pub enum TypeExpr {
    Nat,
    Option(Box<TypeExpr>),
    Ref(Box<TypeExpr>),
    Unit,
    Unary{input: Box<TypeExpr>, output: Box<TypeExpr>},  // (input -> output)
}

#[derive(Eq, PartialEq, Clone, Debug, Hash, Ord, PartialOrd)]
pub struct Identifier(pub String);

#[derive(Eq, PartialEq, Clone, Debug)]
pub enum AstNode<A: Default=()> {
    Identifier(Identifier),
    GlobalArg,

    Zero,
    Unit, // ()
    Some(Box<Term<A>>), // SOME
    None(Box<TypeExpr>), // NONE
    Ref(Box<Term<A>>), // ref
    Exception, // :-/

    Increment(Box<Term<A>>), // ++
    Decrement(Box<Term<A>>), // --
    UnwrapOption(Box<Term<A>>), // ?
    ReadRef(Box<Term<A>>), // !
    WriteRef{ref_: Box<Term<A>>, value: Box<Term<A>>}, // (:= ref_ value)
    Catch{try_: Box<Term<A>>, catch: Box<Term<A>>},  // (| try_ except)

    Ifz{cond: Box<Term<A>>, then: Box<Term<A>>, else_: Box<Term<A>>},  // (ifz conf then else_)
    // [var: type_ <- value result]
    Let{var: Identifier, type_: Box<TypeExpr>, value: Box<Term<A>>, result: Box<Term<A>>},
    // {var: type_ . result}
    Unary{var: Identifier, type_: Box<TypeExpr>, result: Box<Term<A>>},
    Multi(Vec<Term<A>>),  // ($ ...)

    Apply{func: Box<Term<A>>, arg: Box<Term<A>>},  // (func arg)
}

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct Term<A: Default=()> {
    pub(crate) node: AstNode<A>,
    pub(crate) annotation: A,
}

pub type UnboundIdentifiers = HashSet<Identifier>;

pub type Expr = Term<Rc<UnboundIdentifiers>>;
pub type ExprNode = AstNode<Rc<UnboundIdentifiers>>;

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

impl Expr {
    pub(crate) fn new(node: ExprNode, unbound: Rc<UnboundIdentifiers>) -> Self {
        Self{node, annotation: unbound}
    }

    pub(crate) fn new_leaf(node: ExprNode) -> Self {
        // TASK: potential parse time perf improvement by using an option for the identifiers.
        Self::new(node, UnboundIdentifiers::new().into())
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

    pub(crate) fn into_wrap(self: Box<Self>, f: impl FnOnce(Box<Self>) -> ExprNode) -> Box<Self> {
        let unbound = self.annotation.clone();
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

impl Display for ExprNode {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Identifier(id) => write!(f, "{id}"),
            Self::GlobalArg => write!(f, "#arg"),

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

impl Display for Expr {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.node.fmt(f)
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

    impl Expr {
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
            match &self.node {
                ExprNode::Identifier(ident) => Ok(Some(
                    bindings
                        .get(&ident)
                        .ok_or(UndefinedIdentifier(ident.clone()))?
                        .clone()
                )),
                ExprNode::GlobalArg => Ok(Some(TypeExpr::Option(TypeExpr::Nat.into()))),

                ExprNode::Zero => Ok(Some(TypeExpr::Nat)),
                ExprNode::Unit => Ok(Some(TypeExpr::Unit)),
                ExprNode::Some(inner ) => inner
                    .compute_type_impl(bindings).map(|x| x.map(|inner_t|
                        TypeExpr::Option(Box::new(inner_t))
                )),
                ExprNode::None(inner_t) => Ok(Some(TypeExpr::Option(Box::clone(inner_t)))),
                ExprNode::Ref(inner) => inner
                    .compute_type_impl(bindings).map(|x| x.map(|inner_t|
                        TypeExpr::Ref(Box::new(inner_t))
                )),
                ExprNode::Exception => Ok(None),

                ExprNode::Increment(inner) | ExprNode::Decrement(inner) => inner
                    .compute_type_impl(bindings).and_then(|maybe_inner_t|
                        match maybe_inner_t {
                            None => Ok(Some(TypeExpr::Nat)),
                            Some(TypeExpr::Nat) => Ok(Some(TypeExpr::Nat)),
                            Some(other) => Err(TypeMismatch {
                                expected: ExpectedType::Exact(TypeExpr::Nat), actual: other.clone()
                            }),
                        }
                ),
                ExprNode::UnwrapOption(inner) => inner
                    .compute_type_impl(bindings).and_then(|maybe_inner_t|
                        match maybe_inner_t {
                            None => Ok(None),
                            Some(TypeExpr::Option(wrapped)) => Ok(Some(*wrapped)),
                            Some(other) => Err(TypeMismatch {
                                expected: ExpectedType::Description("Option"), actual: other.clone()
                            }),
                        }
                ),
                ExprNode::ReadRef(inner) => inner
                    .compute_type_impl(bindings).and_then(|maybe_inner_t|
                    match maybe_inner_t {
                        None => Ok(None),
                        Some(TypeExpr::Ref(wrapped)) => Ok(Some(*wrapped)),
                        Some(other) => Err(TypeMismatch {
                            expected: ExpectedType::Description("Ref"), actual: other.clone()
                        }),
                    }
                ),
                ExprNode::WriteRef {ref_, value} => {
                    // This behavior is about the only point of ambiguity from the examples - this
                    // could plausibly return the value that was just assigned, similar to C. But
                    // in some ways it is cleaner to return Unit. I have a feeling this is correct.
                    let maybe_ref_t = ref_.compute_type_impl(bindings)?;
                    let maybe_value_t = value.compute_type_impl(bindings)?;
                    match maybe_ref_t {
                        None => match maybe_value_t {
                            None => Ok(None),
                            Some(_) => Ok(Some(TypeExpr::Unit)),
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
                                None => Ok(Some(TypeExpr::Unit)),
                                Some(value_t) => {
                                    if ref_inner_t.as_ref() != &value_t {
                                        Err(TypeMismatch {
                                            expected: ExpectedType::Exact(*ref_inner_t.clone()),
                                            actual: value_t,
                                        })
                                    } else {
                                        Ok(Some(TypeExpr::Unit))
                                    }
                                }
                            }
                        }
                    }
                },
                ExprNode::Catch {try_, catch} => {
                    let maybe_try_t = try_.compute_type_impl(bindings)?;
                    let maybe_catch_t = catch.compute_type_impl(bindings)?;
                    Self::unify(maybe_try_t, maybe_catch_t)
                }

                ExprNode::Ifz {cond, then, else_} => {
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
                ExprNode::Let {var, type_, value, result} => {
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
                ExprNode::Unary {var, type_, result} => {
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
                ExprNode::Multi(exprs) => {
                    let last = exprs.last().expect("Empty multi should be forbidden by parser");
                    for expr in exprs.iter().take(exprs.len() - 1) {
                        expr.compute_type_impl(bindings)?;
                    }
                    last.compute_type_impl(bindings)
                }

                ExprNode::Apply {func, arg} => {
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
