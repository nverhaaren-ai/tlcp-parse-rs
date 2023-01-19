use std::cell::RefCell;
use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::rc::Rc;
use crate::ast::{AstNode, Term, TypeExpr};
use crate::ast::type_check::TypeCheckResult;
use crate::common::RcUtils;
use crate::value::Value;

#[derive(Debug, Eq, PartialEq, Clone)]
pub enum SimpleOp<A: Default + Clone=()> {
    Some,  // SOME
    Ref,  // ref
    Add(u64),  // ++ ...
    Subtract(u64),  // -- ...
    UnwrapOption,
    ReadRef,
    // Box to avoid recursive type
    Catch(Box<Term<A>>),
}

pub trait OpVec<A: Default + Clone=()> {
    fn push_op(&mut self, value: SimpleOp<A>);
}

pub trait OpSlice<A: Default + Clone=()> {
    fn apply<'a, 'expr>(&'a self, value: Rc<Value<'expr>>)
        -> Result<Rc<Value<'expr>>, (&'a Term<A>, &'a Self)>;
}

// May make sense to make this more widely used
pub trait ComputeOpType {
    fn compute_type(&self, inner_type: Option<TypeExpr>) -> TypeCheckResult;
}

#[derive(Debug)]
pub enum ReductionFailure<T> {
    Incompatible(T),
    Noop,
}

impl<A: Default + Clone> SimpleOp<A> {
    const fn op(&self) -> &'static str {
        match self {
            SimpleOp::Some => "SOME",
            SimpleOp::Ref => "ref",
            SimpleOp::Add(_) => "++",
            SimpleOp::Subtract(_) => "--",
            SimpleOp::UnwrapOption => "?",
            SimpleOp::ReadRef => "!",
            SimpleOp::Catch(_) => "|",
        }
    }

    pub fn fmt_front_wrap(&self, f: &mut Formatter<'_>) -> std::fmt::Result where Term<A>: Display {
        let op = self.op();
        match self {
            SimpleOp::Some | SimpleOp::Ref | SimpleOp::UnwrapOption | SimpleOp::ReadRef |
            SimpleOp::Catch(_) =>
                write!(f, "({op} "),
            SimpleOp::Add(n) | SimpleOp::Subtract(n) => {
                for _ in 0..*n {
                    write!(f, "({op} ")?;
                }
                Ok(())
            }
        }
    }

    pub fn fmt_back_wrap(&self, f: &mut Formatter<'_>) -> std::fmt::Result where Term<A>: Display {
        match self {
            SimpleOp::Some | SimpleOp::Ref | SimpleOp::UnwrapOption | SimpleOp::ReadRef =>
                write!(f, ")"),
            SimpleOp::Add(n) | SimpleOp::Subtract(n) => {
                for _ in 0..*n {
                    write!(f, ")")?;
                }
                Ok(())
            }
            SimpleOp::Catch(catch_term) => write!(f, " {catch_term})")
        }
    }

    pub fn fmt_wrapping(&self, f: &mut Formatter<'_>, inner: impl Display)
            -> std::fmt::Result where Term<A>: Display {
        self.fmt_front_wrap(f)?;
        inner.fmt(f)?;
        self.fmt_back_wrap(f)
    }

    fn apply_inner<'a, 'expr>(&'a self, value: Value<'expr>)
            -> Result<Value<'expr>, &'a Term<A>> {
        let error_msg = "internal error: type mismatch passed check";
        Ok(match (&self, value) {
            (SimpleOp::Some, value) => Value::Option(Some(value.into())),
            (SimpleOp::Ref, value) => Value::Ref(RefCell::new(value).into()),
            (SimpleOp::Add(n), Value::Nat(x)) =>
                Value::Nat(x.checked_add(*n).expect("integer overflow")),
            (SimpleOp::Subtract(n), Value::Nat(x)) => Value::Nat(x.saturating_sub(*n)),
            (SimpleOp::UnwrapOption, Value::Option(Some(inner_v))) => *inner_v,
            (SimpleOp::UnwrapOption, Value::Option(None)) => Value::Exception,
            (SimpleOp::ReadRef, Value::Ref(cell)) => cell.as_ref().borrow().clone(),
            (SimpleOp::Catch(catch), Value::Exception) =>  return Err(catch.as_ref()),
            (SimpleOp::Catch(_), value) => value,
            (_, Value::Exception) => Value::Exception,
            _ => panic!("{error_msg}"),
        })
    }

    pub fn apply<'expr>(&'expr self, value: Rc<Value<'expr>>)
                        -> Result<Rc<Value<'expr>>, &'expr Term<A>> {
        Rc::try_map_inner(value, |v| {
            self.apply_inner(v)
        })
    }

    pub fn try_reduce<'a>(&mut self, other: &'a Self) -> Result<(), ReductionFailure<&'a Self>> {
        // Could also reduce Ref with ReadRef, Some and None with UnwrapOption. Probably not very
        // useful until some additional optimizations go in (although reducing increments with
        // decrements probably also not very useful yet).

        // This double match is because we may mutate self in two different ways that are
        // incompatible for the borrow checker.
        match (&self, other) {
            (SimpleOp::Add(ref a), SimpleOp::Subtract(b)) => {
                match (*a).cmp(b) {
                    Ordering::Less => *self = SimpleOp::Subtract(b.checked_sub(*a)
                        .expect("logic error")),
                    Ordering::Equal => return Err(ReductionFailure::Noop),
                    Ordering::Greater => *self = SimpleOp::Add(a.checked_sub(*b)
                        .expect("logic error")),
                };
                return Ok(());
            },
            _ => (),
        };
        Ok(match (self, other) {
            (SimpleOp::Add(a), SimpleOp::Add(b)) |
            (SimpleOp::Subtract(a), SimpleOp::Subtract(b)) => *a += b,
            // If we subtract and then add, the subtraction saturates, so cannot reduce
            _ => return Err(ReductionFailure::Incompatible(other)),
        })
    }

    pub fn wrap_term(self, mut term: Term<A>) -> Term<A> {
        // We short-circuit exceptions in op sequences, so only the first op may be a catch.
        match self {
            SimpleOp::Catch(_) => {
                let annotation = term.annotation.clone();
                return Term{node: AstNode::SingleOp { op: self, value: term.wrap() }, annotation};
            },
            _ => (),
        };
        match &mut term.node {
            AstNode::OpSequence {ops, value: _} => {
                ops.push_op(self);
                return term;
            },
            _ => match term {
                Term{node: AstNode::SingleOp {op, value}, annotation} =>
                    Term{
                        node: AstNode::OpSequence {ops: vec![op, self], value},
                        annotation
                    },
                term => {
                    let annotation = term.annotation.clone();
                    Term {
                        node: AstNode::SingleOp {op: self, value: term.wrap()},
                        annotation
                    }
                },
            },
        }
    }
}

impl<A: Default + Clone> OpVec<A> for Vec<SimpleOp<A>> {
    fn push_op(&mut self, value: SimpleOp<A>) {
        match self.last_mut() {
            None => self.push(value),
            Some(last) => {
                match last.try_reduce(&value) {
                    Ok(()) => (),
                    Err(ReductionFailure::Incompatible(_)) => self.push(value),
                    Err(ReductionFailure::Noop) => assert!(self.pop().is_some()),
                }
            }
        }
    }
}

impl<A: Default + Clone> OpSlice<A> for [SimpleOp<A>] {
    fn apply<'a, 'expr>(&'a self, value: Rc<Value<'expr>>)
            -> Result<Rc<Value<'expr>>, (&'a Term<A>, &'a Self)> {
        let mut current = self;
        Rc::try_map_inner(value, |mut v| {
            while let Some((first, rest)) = current.split_first() {
                match v {
                    Value::Exception => return Ok(v),
                    _ => v = first.apply_inner(v).map_err(|t| (t, rest))?,
                }
                current = rest;
            }
            Ok(v)
        })
    }
}

mod type_check {
    use crate::ast::TypeError::TypeMismatch;
    use crate::ast::{ExpectedType, Expr};
    use super::*;

    impl<A: Default + Clone> ComputeOpType for SimpleOp<A> {
        fn compute_type(&self, inner: Option<TypeExpr>) -> TypeCheckResult {
            match (self, inner) {
                (Self::Catch(catch), None) => catch.compute_type(),
                (_, None) => Ok(None),
                (Self::Some, Some(inner_t)) => Ok(Some(TypeExpr::Option(inner_t.into()))),
                (Self::Ref, Some(inner_t)) => Ok(Some(TypeExpr::Ref(inner_t.into()))),
                (Self::Add(_) | Self::Subtract(_), Some(TypeExpr::Nat)) => Ok(Some(TypeExpr::Nat)),
                (Self::Add(_) | Self::Subtract(_), Some(other_t)) => Err(TypeMismatch {
                    expected: ExpectedType::Exact(TypeExpr::Nat), actual: other_t.clone()
                }),
                (Self::UnwrapOption, Some(TypeExpr::Option(inner_t))) => Ok(Some(*inner_t)),
                (Self::UnwrapOption, Some(other_t)) => Err(TypeMismatch {
                    expected: ExpectedType::Description("Option"), actual: other_t.clone()
                }),
                (Self::ReadRef, Some(TypeExpr::Ref(inner_t))) => Ok(Some(*inner_t)),
                (Self::ReadRef, Some(other_t)) => Err(TypeMismatch {
                    expected: ExpectedType::Description("Ref"), actual: other_t.clone()
                }),
                (Self::Catch(catch), other_t) => Expr::unify_types(
                    catch.compute_type()?, other_t
                ),
            }
        }
    }

    impl<A: Default + Clone> ComputeOpType for [SimpleOp<A>] {
        fn compute_type(&self, mut inner: Option<TypeExpr>) -> TypeCheckResult {
            for op in self {
                inner = op.compute_type(inner)?;
            }
            Ok(inner)
        }
    }
}
