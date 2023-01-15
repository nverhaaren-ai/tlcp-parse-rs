use std::cell::RefCell;
use std::cmp::Ordering;
use std::mem;
use std::rc::Rc;
use crate::ast::Term;
use crate::common::RcUtils;
use crate::value::Value;

#[derive(Debug)]
pub enum SimpleOp<A: Default=()> {
    Some,  // SOME
    Ref,  // ref
    Add(u64),  // ++ ...
    Subtract(u64),  // -- ...
    UnwrapOption,
    ReadRef,
    Catch(Box<Term<A>>),
}

#[derive(Debug)]
pub struct OpSequence<A: Default=()>(Vec<SimpleOp<A>>);

#[derive(Debug)]
pub enum ReductionFailure<T> {
    Incompatible(T),
    Noop,
}

impl<A: Default> SimpleOp<A> {
    fn apply_inner<'expr>(&'expr self, value: Value<'expr>)
            -> Result<Value<'expr>, &'expr Term<A>> {
        let error_msg = "internal error: type mismatch passed check";
        Ok(match &self {
            SimpleOp::Some => Value::Option(Some(value.into())),
            SimpleOp::Ref => Value::Ref(RefCell::new(value).into()),
            SimpleOp::Add(n) => match value {
                Value::Nat(x) => Value::Nat(x.checked_add(*n).expect("integer overflow")),
                _ => panic!("{error_msg}"),
            },
            SimpleOp::Subtract(n) => match value {
                Value::Nat(x) => Value::Nat(x.saturating_sub(*n)),
                _ => panic!("{error_msg}"),
            },
            SimpleOp::UnwrapOption => match value {
                Value::Option(Some(inner_v)) => *inner_v,
                Value::Option(None) => Value::Exception,
                _ => panic!("{error_msg}"),
            },
            SimpleOp::ReadRef => match value {
                Value::Ref(cell) => cell.borrow().clone(),
                _ => panic!("{error_msg}"),
            },
            SimpleOp::Catch(catch) => match value {
                Value::Exception => return Err(catch.as_ref()),
                _ => value,
            }
        })
    }

    pub fn apply<'expr>(&'expr self, value: Rc<Value<'expr>>)
                        -> Result<Rc<Value<'expr>>, &'expr Term<A>> {
        Rc::try_map_inner(value, |mut v| {
            self.apply_inner(v)
        })
    }

    pub fn try_reduce<'a>(&mut self, other: &'a Self) -> Result<(), ReductionFailure<&'a Self>> {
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
}

impl<A: Default> OpSequence<A> {
    pub fn apply<'expr>(&'expr self, value: Rc<Value<'expr>>)
            -> Result<Rc<Value<'expr>>, &'expr Term<A>> {
        Rc::try_map_inner(value, |mut v| {
            for op in self.0.iter() {
                match v {
                    Value::Exception => return Ok(v),
                    _ => {v = op.apply_inner(v)?;},
                }
            }
            Ok(v)
        })
    }

    pub fn push(&mut self, value: SimpleOp<A>) {
        match self.0.last_mut() {
            None => self.0.push(value),
            Some(last) => {
                match last.try_reduce(&value) {
                    Ok(()) => (),
                    Err(ReductionFailure::Incompatible(_)) => self.0.push(value),
                    Err(ReductionFailure::Noop) => assert!(self.0.pop().is_some()),
                }
            }
        }
    }
}

impl<A: Default> From<Vec<SimpleOp<A>>> for OpSequence<A> {
    fn from(value: Vec<SimpleOp<A>>) -> Self {
        Self(value)
    }
}
