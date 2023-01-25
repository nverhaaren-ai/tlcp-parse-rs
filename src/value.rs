use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::mem;
use std::rc::Rc;
use itertools::Itertools;
use crate::ast::{Expr, ExprNode};
use crate::ast::op_sequence::{ActionQueue, DelayedAction};
use crate::{Identifier, Unary, Value};
use crate::common::RcUtils;

pub type Bindings<'expr> = HashMap<Identifier, Rc<Value<'expr>>>;

impl<'expr> Display for Unary<'expr> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        if !self.bindings.is_empty() {
            let mut items: Vec<_> = self.bindings.iter().collect();
            items.sort_by_key(|(id, _)| *id);
            let bindings_str = items
                .iter()
                .map(|(id, val)| format!("{id} <- {val}"))
                .join("; ");

            write!(f, "{{{} . {} [{bindings_str}]}}", self.var, self.expr)
        } else {
            write!(f, "{{{} . {}}}", self.var, self.expr)
        }
    }
}

impl Display for Value<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Nat(x) => write!(f, "{x}"),
            Self::Option(Some(val)) => write!(f, "(SOME {val})"),
            Self::Option(None) => write!(f, "NONE"),
            Self::Ref(cell) => write!(f, "(ref {})", cell.as_ref().borrow()),
            Self::Unit => write!(f, "()"),
            Self::Unary(val) => write!(f, "{val}"),
            Self::Exception => write!(f, ":-/"),
        }
    }
}

const QUEUE_SIZE_LIMIT: usize = 8 * 1024;

impl Expr {
    fn map_inner<'expr, F>(mut v: Rc<Value<'expr>>, f: F) -> Rc<Value<'expr>>
    where F: FnOnce(Value<'expr>) -> Value<'expr> {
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

    pub fn evaluate_impl<'expr>(&'expr self, bindings: &mut Bindings<'expr>) -> Rc<Value<'expr>> {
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

                    ExprNode::Ifz { cond, then, else_ } => {
                        let cond_v = cond.evaluate_impl(bindings);
                        match *cond_v {
                            Value::Nat(0) => then.evaluate_impl(bindings),
                            Value::Nat(_) => else_.evaluate_impl(bindings),
                            Value::Exception => cond_v,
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
                        let limited_bindings = current.annotation.iter()
                            .map(|id| (id.clone(), bindings.get(id).expect(error_msg).clone()))
                            .collect();
                        Value::Unary(Unary {
                            var,
                            expr: &result.as_ref(),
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
                        let func_v = func.evaluate_impl(bindings);
                        match func_v.as_ref() {
                            Value::Unary(Unary { var, expr: parse_result, bindings: func_bindings }) => {
                                let arg_v = arg.evaluate_impl(bindings);
                                match *arg_v {
                                    Value::Exception => arg_v,
                                    _ => {
                                        let mut eval_bindings = func_bindings.clone();
                                        assert!(eval_bindings.insert((*var).clone(), arg_v).is_none(), "{error_msg}");
                                        parse_result.evaluate_impl(&mut eval_bindings)
                                    }
                                }
                            },
                            Value::Exception => func_v,
                            _ => panic!("{error_msg}"),
                        }
                    }
                }
            };
            match Rc::try_map_inner(result, |v| delayed_actions.apply(v)) {
                Ok(result) => {
                    // println!("evaluated to {result:?}");
                    return result
                },
                Err(term) => current = term,
            }
        }
    }
}
