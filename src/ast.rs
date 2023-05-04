pub mod op_sequence;

use std::borrow::Cow;
use std::collections::HashSet;
use std::error::Error;
use std::fmt::{Debug, Display, Formatter};
use std::rc::Rc;
use itertools::Itertools;
use serde::{Deserialize, Serialize};
use crate::ast::op_sequence::{Op, SimpleOp};
use crate::{ExpectedType, Identifier, TypeError, TypeExpr, TypeCheckResult, Annotation};

pub use type_check::Bindings as TypeBindings;

#[derive(Eq, PartialEq, Clone, Debug, Serialize, Deserialize)]
pub enum AstNode<A: Annotation> {
    Identifier(Identifier),
    GlobalArg,

    SingleOp{op: Op<A>, value: Box<Term<A>>},
    OpSequence{ops: Vec<SimpleOp>, value: Box<Term<A>>},

    Zero,
    Unit, // ()
    None(TypeExpr), // NONE
    Exception, // :-/

    WriteRef{ref_: Box<Term<A>>, value: Box<Term<A>>}, // (:= ref_ value)

    // [var: type_ <- value result]
    Let{var: Identifier, type_: TypeExpr, value: Box<Term<A>>, result: Box<Term<A>>},
    // {var: type_ . result}
    Unary{var: Identifier, type_: TypeExpr, result: Box<Term<A>>},
    Multi(Vec<Term<A>>),  // ($ ...)

    Apply{func: Box<Term<A>>, arg: Box<Term<A>>},  // (func arg)
}

#[derive(Eq, PartialEq, Clone, Debug, Serialize, Deserialize)]
pub struct Term<A: Annotation> {
    pub node: AstNode<A>,
    pub annotation: A,
}

pub type UnboundIdentifiers = HashSet<Identifier>;
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ExprAnnotation {
    pub unbound_identifiers: Rc<UnboundIdentifiers>,
    pub id: usize,
}
impl Annotation for ExprAnnotation {}

pub type Expr = Term<ExprAnnotation>;
pub type ExprNode = AstNode<ExprAnnotation>;

#[derive(Debug, Copy, Clone, Default)]
pub struct ExprBuilder(usize);

impl ExprAnnotation {
    pub(crate) fn new(unbound_identifiers: Rc<UnboundIdentifiers>, id: usize) -> Self {
        Self { unbound_identifiers, id }
    }
}

impl ExprBuilder {
    fn next_id(&mut self) -> usize {
        let result = self.0;
        self.0 += 1;
        result
    }

    pub fn make_expr(&mut self, node: ExprNode, unbound: Rc<UnboundIdentifiers>) -> Expr {
        Expr{node, annotation: ExprAnnotation::new(unbound, self.next_id())}
    }

    pub fn make_leaf(&mut self, node: ExprNode) -> Expr {
        // TASK: potential parse time perf improvement by using an option for the identifiers.
        self.make_expr(node, UnboundIdentifiers::new().into())
    }
}

impl Expr {
    pub(crate) fn new_id(mut self, builder: &mut ExprBuilder) -> Self {
        self.annotation.id = builder.next_id();
        self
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

impl<A: Annotation> Term<A> {
    /// Wrap in a box so that it can be used by another term. If an OpSequence, shrink_to_fit as no
    /// more ops will be added.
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

    pub fn map_annotations<B: Annotation>(self, f: &mut impl FnMut(A) -> B) -> Term<B> {
        let Term { node, annotation } = self;
        let annotation = f(annotation);
        let node = match node {
            AstNode::Identifier(id) => AstNode::Identifier(id),
            AstNode::GlobalArg => AstNode::GlobalArg,
            AstNode::Zero => AstNode::Zero,
            AstNode::Unit => AstNode::Unit,
            AstNode::None(expr) => AstNode::None(expr),
            AstNode::Exception => AstNode::Exception,

            AstNode::SingleOp { op, value } => AstNode::SingleOp {
                op: op.map_annotations(f), value: value.map_annotations(f).into(),
            },
            AstNode::OpSequence { ops, value } => AstNode::OpSequence {
                ops, value: value.map_annotations(f).into(),
            },
            AstNode::WriteRef { ref_, value } => AstNode::WriteRef {
                ref_: ref_.map_annotations(f).into(), value: value.map_annotations(f).into(),
            },
            AstNode::Let { var, type_, value, result } => AstNode::Let {
                var, type_,
                value: value.map_annotations(f).into(),
                result: result.map_annotations(f).into(),
            },
            AstNode::Unary { var, type_, result} => AstNode::Unary {
                var, type_, result: result.map_annotations(f).into(),
            },
            AstNode::Multi(terms) =>
                AstNode::Multi(terms.into_iter().map(|x| x.map_annotations(f)).collect()),
            AstNode::Apply { func, arg } => AstNode::Apply {
                func: func.map_annotations(f).into(), arg: arg.map_annotations(f).into()
            },
        };
        Term { node, annotation }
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

impl<A: Annotation> Display for AstNode<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Identifier(id) => write!(f, "{id}"),
            Self::GlobalArg => write!(f, "#arg"),

            Self::SingleOp {op: Op::Simple(op), value} => op.fmt_wrapping(f, value),
            Self::SingleOp {op: Op::Ifz {then, else_}, value} => {
                write!(f, "(ifz {value} {then} {else_})")
            },
            Self::SingleOp {op: Op::Catch(term), value} =>
                write!(f, "(| {value} {term})"),
            Self::OpSequence {ops, value} => {
                for op in ops {
                    op.fmt_front_wrap(f)?;
                }
                std::fmt::Display::fmt(&value, f)?;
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

            Self::Let {var, type_, value, result} =>
                write!(f, "[{var}: {type_} <- {value} {result}]"),
            Self::Unary {var, type_, result} => write!(
                f, "{{{var}: {type_} . {result}}}"),
            Self::Multi(exprs) => write!(f, "($ {})", exprs.iter().join(" ")),

            Self::Apply {func, arg} => write!(f, "({func} {arg})"),
        }
    }
}

impl<A: Annotation> Display for Term<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.node, f)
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

    pub type Bindings = HashMap<Identifier, TypeExpr>;
    impl<A: Annotation> Term<A> {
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

        pub(crate) fn compute_type_impl(&self, bindings: &mut Bindings) -> TypeCheckResult {
            match &self.node {
                AstNode::Identifier(ident) => Ok(Some(
                    bindings
                        .get(&ident)
                        .ok_or(UndefinedIdentifier(ident.clone()))?
                        .clone()
                )),
                AstNode::GlobalArg => Ok(Some(TypeExpr::Option(TypeExpr::Nat.into()))),

                AstNode::SingleOp {op, value} =>
                    op.compute_type(value.compute_type_impl(bindings)?, bindings),
                AstNode::OpSequence {ops, value} =>
                    <Vec<_> as Borrow<[SimpleOp]>>::borrow(ops)
                        .compute_type(value.compute_type_impl(bindings)?, bindings),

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
                                    expected: ExpectedType::Description("Ref".into()),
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
                            expected: ExpectedType::Description("function".into()),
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
