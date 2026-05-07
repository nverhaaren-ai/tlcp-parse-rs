mod formatting;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::mem;
use std::rc::Rc;
use crate::ast::{Expr, ExprAnnotation, ExprNode};
use crate::ast::op_sequence::{ActionQueue, DelayedAction};
use crate::{Annotation, ExprValue, Identifier, Unary, Value};
use crate::common::RcUtils;
use crate::value::formatting::{ContextWrapped, FormattingContext};

pub type Bindings<'expr, A> = HashMap<Identifier, Rc<Value<'expr, A>>>;

impl<A: Annotation> Display for Unary<'_, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let context: FormattingContext<'_, A> = FormattingContext::new();
        let context: RefCell<_> = context.into();
        let wrapped = ContextWrapped::new(self, &context);
        std::fmt::Display::fmt(&wrapped, f)
    }
}

impl<A: Annotation> Display for Value<'_, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let context: FormattingContext<'_, A> = FormattingContext::new();
        let context: RefCell<_> = context.into();
        let wrapped = ContextWrapped::new(self, &context);
        std::fmt::Display::fmt(&wrapped, f)
    }
}

const QUEUE_SIZE_LIMIT: usize = 8 * 1024;

impl Expr {
    fn map_inner<'expr, F>(mut v: Rc<ExprValue<'expr>>, f: F) -> Rc<ExprValue<'expr>>
    where F: FnOnce(ExprValue<'expr>) -> ExprValue<'expr> {
        match *v {
            Value::Exception => v,
            _ => {
                let contents = Rc::make_mut(&mut v);
                let inner_v = mem::take(contents);
                *contents = f(inner_v);
                v
            }
        }
    }

    pub fn evaluate_impl<'expr>(&'expr self, bindings: &mut Bindings<'expr, ExprAnnotation>)
            -> Rc<ExprValue<'expr>> {
        // println!("evaluating {self:?} ...");
        let error_msg = "internal error: type mismatch passed check";
        let mut current = self;
        let mut delayed_actions = ActionQueue::new(QUEUE_SIZE_LIMIT);
        loop {
            let result = 'result: loop {
                break match &current.node {
                    ExprNode::Identifier(id) => {
                        bindings.get(id).expect(error_msg).clone()
                    },
                    ExprNode::GlobalArg => bindings
                        .get(&Identifier("#arg".into()))
                        .expect("#arg is an always-defined builtin")
                        .clone(),

                    ExprNode::SingleOp { op, value } => {
                        delayed_actions.push_action_front(DelayedAction::SingleOp(op));
                        current = value.as_ref();
                        continue;
                    },
                    ExprNode::OpSequence { ops, value } => {
                        delayed_actions.push_action_front(DelayedAction::SimpleOpSlice(ops.as_slice()));
                        current = value.as_ref();
                        continue;
                    }

                    ExprNode::Zero => Value::Nat(0).into(),
                    ExprNode::Unit => Value::Unit.into(),
                    ExprNode::None(_) => Value::Option(None).into(),
                    ExprNode::Exception => Value::Exception.into(),

                    ExprNode::WriteRef { ref_, value } => {
                        let ref_v = ref_.evaluate_impl(bindings);
                        match &*ref_v {
                            Value::Ref(cell) => {
                                let value_v = value.evaluate_impl(bindings);
                                Self::map_inner(value_v, |v| {
                                    cell.replace(v);
                                    Value::Unit
                                })
                            },
                            Value::Exception => ref_v,
                            _ => panic!("{error_msg}"),
                        }
                    },

                    ExprNode::Let { var, type_: _, value, result } => {
                        let value_v = value.evaluate_impl(bindings);
                        match *value_v {
                            Value::Exception => value_v,
                            _ => {
                                assert!(bindings.insert(var.clone(), value_v).is_none(), "{error_msg}");
                                let result_v = result.evaluate_impl(bindings);
                                bindings.remove(var).expect(error_msg);
                                result_v
                            }
                        }
                    },
                    ExprNode::Unary { var, type_: _, result } => {
                        let limited_bindings = current.annotation.unbound_identifiers.iter()
                            .map(|id| (id.clone(), bindings.get(id).expect(error_msg).clone()))
                            .collect();
                        Value::Unary(Unary {
                            var,
                            term: &result.as_ref(),
                            bindings: limited_bindings,
                        }).into()
                    },
                    ExprNode::Multi(exprs) => {
                        let last = exprs.last().expect("incorrect parse");
                        for expr in exprs.iter().take(exprs.len() - 1) {
                            let val = expr.evaluate_impl(bindings);
                            match *val {
                                Value::Exception => break 'result val,
                                _ => (),
                            }
                        }
                        last.evaluate_impl(bindings)
                    }

                    ExprNode::Apply { func, arg } => {
                        delayed_actions.push_action_front(DelayedAction::Apply1(arg.as_ref()));
                        current = func.as_ref();
                        continue;
                    }
                }
            };
            match Rc::try_map_inner(result, |v| delayed_actions.apply(bindings, v)) {
                Ok(result) => {
                    // println!("evaluated to {result:?}");
                    return result
                },
                Err(term) => current = term,
            }
        }
    }
}
