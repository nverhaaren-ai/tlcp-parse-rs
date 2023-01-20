pub mod op_sequence;

use std::borrow::Cow;
use std::collections::HashSet;
use std::error::Error;
use std::fmt::{Display, Formatter};
use std::rc::Rc;
use itertools::Itertools;
use crate::ast::op_sequence::{Op, SimpleOp};

#[derive(Eq, PartialEq, Clone, Debug, Hash)]
pub enum TypeExpr {
    Nat,
    Option(Box<TypeExpr>),
    Ref(Box<TypeExpr>),
    Unit,
    Unary{input: Box<TypeExpr>, output: Box<TypeExpr>},  // (input -> output)
}

#[derive(Eq, PartialEq, Clone, Debug, Hash, Ord, PartialOrd)]
pub struct Identifier(pub(crate) String);

#[derive(Eq, PartialEq, Clone, Debug)]
pub(crate) enum AstNode<A: Default + Clone=()> {
    Identifier(Identifier),
    GlobalArg,

    SingleOp{op: Op<A>, value: Box<Term<A>>},
    OpSequence{ops: Vec<SimpleOp>, value: Box<Term<A>>},

    Zero,
    Unit, // ()
    None(TypeExpr), // NONE
    Exception, // :-/

    WriteRef{ref_: Box<Term<A>>, value: Box<Term<A>>}, // (:= ref_ value)

    Ifz{cond: Box<Term<A>>, then: Box<Term<A>>, else_: Box<Term<A>>},  // (ifz conf then else_)
    // [var: type_ <- value result]
    Let{var: Identifier, type_: TypeExpr, value: Box<Term<A>>, result: Box<Term<A>>},
    // {var: type_ . result}
    Unary{var: Identifier, type_: TypeExpr, result: Box<Term<A>>},
    Multi(Vec<Term<A>>),  // ($ ...)

    Apply{func: Box<Term<A>>, arg: Box<Term<A>>},  // (func arg)
}

#[derive(Eq, PartialEq, Clone, Debug)]
pub struct Term<A: Default + Clone=()> {
    pub(crate) node: AstNode<A>,
    pub(crate) annotation: A,
}

pub type UnboundIdentifiers = HashSet<Identifier>;

// Should we actually just expose an interface? Probably.
// Especially since the annotation type is bound to change.
pub type Expr = Term<Rc<UnboundIdentifiers>>;
pub(crate) type ExprNode = AstNode<Rc<UnboundIdentifiers>>;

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
}

impl<A: Default + Clone> Term<A> {
    pub(crate) fn wrap(mut self) -> Box<Self> {
        match &mut self.node {
            AstNode::OpSequence {ops, value: _} => ops.shrink_to_fit(),
            _ => (),
        };
        Box::new(self)
    }

    pub(crate) fn wrap_with_node(self, f: impl FnOnce(Box<Self>) -> AstNode<A>) -> Self {
        let annotation = self.annotation.clone();
        Term {node: f(self.wrap()), annotation}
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

            Self::SingleOp {op: Op::Simple(op), value} => op.fmt_wrapping(f, value),
            Self::SingleOp {op: Op::Catch(term), value} =>
                write!(f, "(| {value} {term})"),
            Self::OpSequence {ops, value} => {
                for op in ops {
                    op.fmt_front_wrap(f)?;
                }
                value.fmt(f)?;
                for op in ops.iter().rev() {
                    op.fmt_back_wrap(f)?;
                }
                Ok(())
            },

            Self::Zero => write!(f, "0"),
            Self::Unit => write!(f, "()"),
            Self::None(t_expr) => write!(f, "(NONE {t_expr})"),
            Self::Exception => write!(f, ":-/"),

            Self::WriteRef {ref_, value} => write!(f, "(:= {ref_} {value})"),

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
    use std::borrow::Borrow;
    use std::collections::hash_map::Entry;
    use std::collections::HashMap;
    use super::*;
    use TypeError::*;
    use crate::ast::op_sequence::ComputeOpType;

    // None indicates 'exception type' - i.e. exceptions prevent the type from being knowable
    pub type TypeCheckResult = Result<Option<TypeExpr>, TypeError>;
    type Bindings = HashMap<Identifier, TypeExpr>;

    impl<A: Default + Clone> Term<A> {
        pub fn compute_type(&self) -> TypeCheckResult {
            let mut bindings = Bindings::new();
            self.compute_type_impl(&mut bindings)
        }

        pub(crate) fn unify_types(left: Option<TypeExpr>, right: Option<TypeExpr>) -> TypeCheckResult {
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
                AstNode::Identifier(ident) => Ok(Some(
                    bindings
                        .get(&ident)
                        .ok_or(UndefinedIdentifier(ident.clone()))?
                        .clone()
                )),
                AstNode::GlobalArg => Ok(Some(TypeExpr::Option(TypeExpr::Nat.into()))),

                AstNode::SingleOp {op, value} =>
                    op.compute_type(value.compute_type_impl(bindings)?),
                AstNode::OpSequence {ops, value} =>
                    <Vec<_> as Borrow<[SimpleOp]>>::borrow(ops)
                        .compute_type(value.compute_type_impl(bindings)?),

                AstNode::Zero => Ok(Some(TypeExpr::Nat)),
                AstNode::Unit => Ok(Some(TypeExpr::Unit)),
                AstNode::None(inner_t) => Ok(Some(TypeExpr::Option(inner_t.clone().into()))),
                AstNode::Exception => Ok(None),
                AstNode::WriteRef {ref_, value} => {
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

                AstNode::Ifz {cond, then, else_} => {
                    let maybe_cond_t = cond.compute_type_impl(bindings)?;
                    match maybe_cond_t {
                        Some(TypeExpr::Nat) => (),
                        Some(cond_t) => return Err(TypeMismatch {
                            expected: ExpectedType::Exact(TypeExpr::Nat),
                            actual: cond_t,
                        }),
                        _ => (),
                    }
                    Self::unify_types(then.compute_type_impl(bindings)?,
                                      else_.compute_type_impl(bindings)?)
                },
                AstNode::Let {var, type_, value, result} => {
                    match value.compute_type_impl(bindings)? {
                        Some(value_t) => if type_ != &value_t {
                            return Err(TypeMismatch {
                                expected: ExpectedType::Exact(type_.clone()),
                                actual: value_t,
                            })
                        },
                        None => (),
                    }
                    match bindings.entry(var.clone()) {
                        Entry::Occupied(occ) => Err(RedefinedIdentifier(occ.key().clone())),
                        Entry::Vacant(vac) => {
                            vac.insert(type_.clone());
                            let result_t = result.compute_type_impl(bindings);
                            bindings.remove(&var);
                            result_t
                        }
                    }
                }
                AstNode::Unary {var, type_, result} => {
                    match bindings.entry(var.clone()) {
                        Entry::Occupied(occ) => Err(RedefinedIdentifier(occ.key().clone())),
                        Entry::Vacant(vac) => {
                            vac.insert(type_.clone());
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
                AstNode::Multi(exprs) => {
                    let last = exprs.last().expect("Empty multi should be forbidden by parser");
                    for expr in exprs.iter().take(exprs.len() - 1) {
                        expr.compute_type_impl(bindings)?;
                    }
                    last.compute_type_impl(bindings)
                }

                AstNode::Apply {func, arg} => {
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
