use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::VecDeque;
use std::fmt::{Debug, Display, Formatter};
use std::{iter, mem};
use serde::{Deserialize, Serialize};
use crate::ast::{AstNode, Term, TypeBindings, TypeExpr};
use crate::{Annotation, TypeCheckResult, Unary};
use crate::common::{AbridgedDebugDeque, type_panic};
use crate::Value;
use crate::value::Bindings;

#[derive(Debug, Eq, PartialEq, Clone, Serialize, Deserialize)]
pub enum Op<A: Annotation> {
    Simple(SimpleOp),
    // Box to avoid recursive type
    // TODO: should probably move this out of op due to its unique semantics
    Catch(Box<Term<A>>),  // |
    Ifz {then: Box<Term<A>>, else_: Box<Term<A>>},  // ifz
}

#[derive(Debug, Eq, PartialEq, Clone, Copy, Serialize, Deserialize)]
pub enum SimpleOp {
    Some,  // SOME
    Ref,  // ref
    Add(u64),  // ++ ...
    Subtract(u64),  // -- ...
    UnwrapOption,
    ReadRef,
}

impl<A: Annotation> From<SimpleOp> for Op<A> {
    fn from(value: SimpleOp) -> Self {
        Op::Simple(value)
    }
}

pub trait SimpleOpVec {
    fn push_op(&mut self, value: SimpleOp);
}

pub trait SimpleOpSlice {
    fn apply<'expr, A: Annotation>(&'expr self, value: Value<'expr, A>) -> Value<'expr, A>;
}

pub enum DelayedAction<'expr, A: Annotation> {
    SimpleOpSlice(&'expr[SimpleOp]),
    SingleOp(&'expr Op<A>),
    OpVecDeque(VecDeque<&'expr Op<A>>),
    // Apply actions
    Apply1(&'expr Term<A>),            // Translation of ast node - contents are reference to arg
    Apply0(Unary<'expr, A>),          // Intermediate part of the evaluation of Apply - contains
                                       // the function to apply
    RestoreBindings(Bindings<'expr, A>),  // An action to be taken after calling a function, to restore
                                       // the original context
}

pub struct ActionQueue<'expr, A: Annotation> {
    queue: VecDeque<DelayedAction<'expr, A>>,
    effective_size_limit: usize,
    effective_size: usize,
}

pub trait OpSequence<'expr, A: Annotation> {
    fn push_op_front(&mut self, value: &'expr Op<A>) -> isize;
    fn push_op_back(&mut self, value: &'expr Op<A>) -> isize;
    fn apply<'a>(&'a mut self, value: Value<'expr, A>)
        -> (isize, Result<Value<'expr, A>, &'expr Term<A>>);
}

// May make sense to make this more widely used
pub trait ComputeOpType {
    fn compute_type(&self, inner_type: Option<TypeExpr>, bindings: &mut TypeBindings) -> TypeCheckResult;
}

#[derive(Debug)]
pub enum ReductionFailure<T> {
    Incompatible(T),
    Noop,
}

impl SimpleOp {
    const fn op(&self) -> &'static str {
        match self {
            SimpleOp::Some => "SOME",
            SimpleOp::Ref => "ref",
            SimpleOp::Add(_) => "++",
            SimpleOp::Subtract(_) => "--",
            SimpleOp::UnwrapOption => "?",
            SimpleOp::ReadRef => "!",
        }
    }

    pub fn fmt_front_wrap(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let op = self.op();
        match self {
            SimpleOp::Some | SimpleOp::Ref | SimpleOp::UnwrapOption | SimpleOp::ReadRef =>
                write!(f, "({op} "),
            SimpleOp::Add(n) | SimpleOp::Subtract(n) => {
                for _ in 0..*n {
                    write!(f, "({op} ")?;
                }
                Ok(())
            }
        }
    }

    pub fn fmt_back_wrap(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            SimpleOp::Some | SimpleOp::Ref | SimpleOp::UnwrapOption | SimpleOp::ReadRef =>
                write!(f, ")"),
            SimpleOp::Add(n) | SimpleOp::Subtract(n) => {
                for _ in 0..*n {
                    write!(f, ")")?;
                }
                Ok(())
            },
        }
    }

    pub fn fmt_wrapping(&self, f: &mut Formatter<'_>, inner: impl Display) -> std::fmt::Result {
        self.fmt_front_wrap(f)?;
        inner.fmt(f)?;
        self.fmt_back_wrap(f)
    }

    fn apply_inner<'a, 'expr, A: Annotation>(&'a self, value: Value<'expr, A>)
            -> Value<'expr, A> {
        let error_msg = "internal error: type mismatch passed check";
        match (&self, value) {
            (_, Value::Exception) => Value::Exception,
            (SimpleOp::Some, value) => Value::Option(Some(value.into())),
            (SimpleOp::Ref, value) => Value::Ref(RefCell::new(value).into()),
            (SimpleOp::Add(n), Value::Nat(x)) =>
                Value::Nat(x.checked_add(*n).expect("integer overflow")),
            (SimpleOp::Subtract(n), Value::Nat(x)) => Value::Nat(x.saturating_sub(*n)),
            (SimpleOp::UnwrapOption, Value::Option(Some(inner_v))) => *inner_v,
            (SimpleOp::UnwrapOption, Value::Option(None)) => Value::Exception,
            (SimpleOp::ReadRef, Value::Ref(cell)) => cell.as_ref().borrow().clone(),
            _ => panic!("{error_msg}"),
        }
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

    pub(crate) fn wrap_term<A: Annotation>(self, mut term: Term<A>) -> Term<A> {
        // Used by the parser to handle when an operation syntactically wraps a term, but a
        // reduction may be possible.
        match &mut term.node {
            AstNode::OpSequence {ops, value: _} => {
                ops.push_op(self);
                return term;
            },
            _ => match term {
                Term{
                    node: AstNode::SingleOp {op: Op::Simple(op), value},
                    annotation
                } =>
                    Term{
                        node: AstNode::OpSequence {ops: vec![op, self], value},
                        annotation
                    },
                term => term.wrap_with_node(|term| AstNode::SingleOp {
                    op: Op::Simple(self), value: term
                }),
            },
        }
    }
}

impl<A: Annotation> Op<A> {
    pub fn apply<'expr>(&'expr self, value: Value<'expr, A>)
            -> Result<Value<'expr, A>, &'expr Term<A>> {
        let error_msg = "internal error: type mismatch passed check";
        match (&self, value) {
            (Op::Catch(catch), Value::Exception) => Err(catch.as_ref()),
            (Op::Catch(_), value) => Ok(value),
            (_, Value::Exception) => Ok(Value::Exception),

            (Op::Ifz {then, else_: _}, Value::Nat(0)) => Err(then),
            (Op::Ifz {then: _, else_}, Value::Nat(_)) => Err(else_),
            (Op::Ifz {then: _, else_: _}, _) => panic!("{error_msg}"),
            (Op::Simple(op), value) => Ok(op.apply_inner(value)),
        }
    }

    pub(crate) fn wrap_term(self, term: Term<A>) -> Term<A> {
        match &self {
            Op::Simple(op) => op.wrap_term(term),
            _ => term.wrap_with_node(|term| AstNode::SingleOp {op: self, value: term}),
        }
    }

    pub fn map_annotations<B: Annotation>(self, f: &mut impl FnMut(A) -> B) -> Op<B> {
        match self {
            Op::Simple(simple) => Op::Simple(simple),
            Op::Catch(t) => Op::Catch(t.map_annotations(f).into()),
            Op::Ifz { then, else_ } => Op::Ifz {
                then: then.map_annotations(f).into(),
                else_: else_.map_annotations(f).into(),
            }
        }
    }
}

impl SimpleOpVec for Vec<SimpleOp> {
    fn push_op(&mut self, value: SimpleOp) {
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

impl<'expr, A: Annotation> OpSequence<'expr, A> for VecDeque<&'expr Op<A>> {
    fn push_op_front(&mut self, value: &'expr Op<A>) -> isize {
        // todo: try to collapse
        self.push_front(value);
        1
    }

    #[allow(unused)]
    fn push_op_back(&mut self, value: &'expr Op<A>) -> isize {
        // todo: try to collapse
        self.push_back(value);
        1
    }

    fn apply<'a>(&'a mut self, mut value: Value<'expr, A>)
            -> (isize, Result<Value<'expr, A>, &'expr Term<A>>) {
        let mut popped_count: isize = 0;
        while let Some(op) = self.pop_front() {
            popped_count = popped_count.checked_sub(1).expect("overflow");
            match op.apply(value) {
                Ok(result) => value = result,
                err@Err(_) => return (popped_count, err)
            }
        };
        (popped_count, Ok(value))
    }
}

impl SimpleOpSlice for [SimpleOp] {
    fn apply<'expr, A: Annotation>(&'expr self, mut value: Value<'expr, A>)
            -> Value<'expr, A> {
        if value.is_exception() {
            return value;
        }
        let mut current = self;
        while let Some((first, rest)) = current.split_first() {
            value = first.apply_inner(value);
            current = rest;
        }
        value
    }
}

impl<'expr, A: Annotation> DelayedAction<'expr, A> {
    // Requires SingleOp variant
    // Mutates, then returns the result for possible chaining
    pub fn single_to_deque(&mut self) -> &mut Self {
        match self {
            Self::SingleOp(op) =>
                *self = Self::OpVecDeque(iter::once(*op).collect()),
            _ => panic!("single_to_deque should have been called with SingleOp variant"),
        };
        self
    }

    // Requires OpVecDeque variant
    pub fn get_deque_mut(&mut self) -> &mut VecDeque<&'expr Op<A>> {
        match self {
            Self::OpVecDeque(inner) => inner,
            _ => panic!("get_deque_mut should have been called with OpVecDeque variant")
        }
    }

    pub fn effective_size(&self) -> isize {
        match self {
            Self::SingleOp(_) => 1,
            Self::SimpleOpSlice(_) => 1,
            Self::OpVecDeque(deque) => deque.len() as isize,
            Self::Apply0(_) => 1,
            Self::Apply1(_) => 1,
            Self::RestoreBindings(_) => 1,
        }
    }
}

impl<'expr, A: Annotation> Debug for DelayedAction<'expr, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SimpleOpSlice(inner) =>
                f.debug_tuple("SimpleOpSlice").field(inner).finish(),
            Self::SingleOp(inner) =>
                f.debug_tuple("SimpleOp").field(inner).finish(),
            Self::OpVecDeque(deque) =>
                f.debug_tuple("OpVecDeque")
                    .field(&AbridgedDebugDeque::new(deque, 10)).finish(),
            Self::Apply1(inner) =>
                f.debug_tuple("Apply1").field(inner).finish(),
            Self::Apply0(inner) =>
                f.debug_tuple("Apply0").field(inner).finish(),
            Self::RestoreBindings(inner) =>
                f.debug_tuple("RestoreBindings").field(inner).finish(),
        }
    }
}

impl<'expr, A: Annotation> ActionQueue<'expr, A> {
    fn check_invariants(&self) {
        // These may be in enough of a hot loop to warrant being debug asserts
        assert!(self.effective_size >= self.queue.len(), "{} < {}: {:?}",
                self.effective_size, self.queue.len(), self.queue);
        if self.effective_size > self.effective_size_limit {
            // Pretty print is nice but often too expanded
            panic!("{} > {}: {:?}", self.effective_size, self.effective_size_limit, self)
        }
    }

    pub fn new(effective_size_limit: usize) -> Self {
        Self {queue: VecDeque::new(), effective_size_limit, effective_size: 0}
    }

    pub fn push_action_front(&mut self, value: DelayedAction<'expr, A>) -> isize {
        let result = match (value, self.queue.front()) {
            (DelayedAction::SingleOp(op), _) => self.push_op_front(op),
            (action@DelayedAction::OpVecDeque(_), _) => {
                let result = action.effective_size();
                self.queue.push_front(action);
                result
            },
            // If there are two subsequent binding restores then the front one would be shadowed by
            // the second anyway - this helps for a true tail call optimization
            (DelayedAction::RestoreBindings(_), Some(DelayedAction::RestoreBindings(_))) => 0,
            (action, _) => {
                self.queue.push_front(action);
                1
            }
        };
        self.effective_size = self.effective_size.checked_add_signed(result)
            .expect("logic error or overflow");
        self.check_invariants();
        result
    }

    #[allow(unused)]
    pub fn push_action_back(&mut self, value: DelayedAction<'expr, A>) -> isize {
        self.check_invariants();
        let result = match value {
            DelayedAction::SingleOp(op) => self.push_op_back(op),
            action@DelayedAction::OpVecDeque(_) => {
                let result = action.effective_size();
                self.queue.push_back(action);
                result
            },
            action => {
                self.queue.push_back(action);
                1
            },
        };
        self.effective_size = self.effective_size.checked_add_signed(result)
            .expect("logic error or overflow");
        self.check_invariants();
        result
    }

    fn push_op_front(&mut self, value: &'expr Op<A>) -> isize {
        match self.queue.front_mut() {
            Some(action@DelayedAction::SingleOp(_)) =>
                action.single_to_deque().get_deque_mut().push_op_front(value),
            Some(DelayedAction::OpVecDeque(deque)) =>
                deque.push_op_front(value),
            _ => {
                self.queue.push_front(DelayedAction::SingleOp(value));
                1
            },
        }
    }

    fn push_op_back(&mut self, value: &'expr Op<A>) -> isize {
        match self.queue.back_mut() {
            Some(action@DelayedAction::SingleOp(_)) =>
                action.single_to_deque().get_deque_mut().push_op_back(value),
            Some(DelayedAction::OpVecDeque(deque)) =>
                deque.push_op_back(value),
            _ => {
                self.queue.push_back(DelayedAction::SingleOp(value));
                1
            },
        }
    }

    pub fn apply(&mut self, bindings: &mut Bindings<'expr, A>, value: Value<'expr, A>)
            -> Result<Value<'expr, A>, &'expr Term<A>> {
        let result = self.apply_impl(bindings, value);
        self.check_invariants();
        result
    }

    fn apply_impl(&mut self, bindings: &mut Bindings<'expr, A>, value: Value<'expr, A>)
            -> Result<Value<'expr, A>, &'expr Term<A>> {
        let mut current = value;
        while let Some(action) = self.queue.front_mut() {
            match action {
                DelayedAction::SingleOp(op) => {
                    let op = *op;
                    self.queue.pop_front();
                    self.effective_size = self.effective_size.checked_sub(1)
                        .expect("logic error");
                    current = op.apply(current)?;
                    self.check_invariants();
                },
                DelayedAction::SimpleOpSlice(ops) => {
                    let ops = *ops;
                    self.queue.pop_front();
                    self.effective_size = self.effective_size.checked_sub(1)
                        .expect("logic error");
                    current = ops.apply(current);
                    self.check_invariants();
                },
                DelayedAction::OpVecDeque(ops) => {
                    let (reduced, result) = ops.apply(current);
                    assert!(reduced <= 0, "{reduced}");
                    self.effective_size = self.effective_size.checked_add_signed(reduced)
                        .expect("logic error or overflow");
                    match result {
                        err@Err(_) => {
                            if ops.is_empty() {
                                self.queue.pop_front();
                            }
                            return err;
                        },
                        Ok(v) => {
                            current = v;
                            // If the above apply did not return Err, then it exhausted the deque
                            assert!(ops.is_empty());
                            self.queue.pop_front();
                            self.check_invariants();
                        }
                    };
                },
                DelayedAction::Apply1(term) => {
                    if current.is_exception() {
                        self.queue.pop_front();
                        self.effective_size = self.effective_size.checked_sub(1)
                            .expect("logic error");
                        self.check_invariants();
                        continue;
                    }
                    let term = *term;
                    match current {
                        Value::Unary(f) => *action = DelayedAction::Apply0(f),
                        _ => type_panic(),
                    };
                    return Err(term);
                },
                DelayedAction::Apply0(f) => {
                    if current.is_exception() {
                        self.queue.pop_front();
                        self.effective_size = self.effective_size.checked_sub(1)
                            .expect("logic error");
                        self.check_invariants();
                        continue;
                    }
                    // Slight awkwardness here due to mixture of refs and ownership - could also pop
                    // earlier in this case and use that value, but that would lead, at least in
                    // code, to matching twice, with the second match assuming cases were eliminated
                    // in the first.
                    let term = f.term;
                    let mut eval_bindings = mem::take(&mut f.bindings);
                    if eval_bindings.insert(f.var.clone(), current.into()).is_some() {
                        type_panic();
                    }
                    let result = DelayedAction::RestoreBindings(
                        mem::replace(bindings, eval_bindings));
                    self.queue.pop_front();
                    self.effective_size = self.effective_size.checked_sub(1)
                        .expect("logic error");
                    self.push_action_front(result);
                    return Err(term);
                },
                DelayedAction::RestoreBindings(orig_bindings) => {
                    // Still need to do this in case of an exception
                    mem::swap(bindings, orig_bindings);
                    // current is unchanged
                    self.queue.pop_front();
                    self.effective_size = self.effective_size.checked_sub(1)
                        .expect("logic error");
                    self.check_invariants();
                }
            }
        };
        Ok(current)
    }
}

impl<'expr, A: Annotation> Debug for ActionQueue<'expr, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActionQueue")
            .field("queue", &AbridgedDebugDeque::new(&self.queue, 10))
            .field("effective_size_limit", &self.effective_size_limit)
            .field("effective_size", &self.effective_size)
            .finish()
    }
}

mod type_check {
    use crate::ExpectedType;
    use crate::TypeError::TypeMismatch;
    use crate::ast::Expr;
    use super::*;

    impl ComputeOpType for SimpleOp {
        fn compute_type(&self, inner: Option<TypeExpr>, _bindings: &mut TypeBindings) -> TypeCheckResult {
            match (self, inner) {
                (_, None) => Ok(None),
                (Self::Some, Some(inner_t)) => Ok(Some(TypeExpr::Option(inner_t.into()))),
                (Self::Ref, Some(inner_t)) => Ok(Some(TypeExpr::Ref(inner_t.into()))),
                (Self::Add(_) | Self::Subtract(_), Some(TypeExpr::Nat)) => Ok(Some(TypeExpr::Nat)),
                (Self::Add(_) | Self::Subtract(_), Some(other_t)) => Err(TypeMismatch {
                    expected: ExpectedType::Exact(TypeExpr::Nat), actual: other_t.clone()
                }),
                (Self::UnwrapOption, Some(TypeExpr::Option(inner_t))) => Ok(Some(*inner_t)),
                (Self::UnwrapOption, Some(other_t)) => Err(TypeMismatch {
                    expected: ExpectedType::Description("Option".into()), actual: other_t.clone()
                }),
                (Self::ReadRef, Some(TypeExpr::Ref(inner_t))) => Ok(Some(*inner_t)),
                (Self::ReadRef, Some(other_t)) => Err(TypeMismatch {
                    expected: ExpectedType::Description("Ref".into()), actual: other_t.clone()
                }),
            }
        }
    }

    impl<A: Annotation> ComputeOpType for Op<A> {
        fn compute_type(&self, inner_type: Option<TypeExpr>, bindings: &mut TypeBindings) -> TypeCheckResult {
            match (self, inner_type) {
                (Self::Simple(op), inner_type) => op.compute_type(inner_type, bindings),
                (Self::Ifz {then, else_}, inner_type) => {
                    match inner_type {
                        Some(TypeExpr::Nat) => (),
                        Some(cond_t) => return Err(TypeMismatch {
                            expected: ExpectedType::Exact(TypeExpr::Nat),
                            actual: cond_t,
                        }),
                        _ => (),
                    }
                    Expr::unify_types(then.compute_type_impl(bindings)?,
                                      else_.compute_type_impl(bindings)?)
                },
                (Self::Catch(catch), None) => catch.compute_type_impl(bindings),
                (Self::Catch(catch), other_t) => Expr::unify_types(
                    catch.compute_type_impl(bindings)?, other_t
                ),
            }
        }
    }

    impl ComputeOpType for [SimpleOp] {
        fn compute_type(&self, mut inner: Option<TypeExpr>, bindings: &mut TypeBindings)
                -> TypeCheckResult {
            for op in self {
                inner = op.compute_type(inner, bindings)?;
            }
            Ok(inner)
        }
    }
}
