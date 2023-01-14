use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::mem;
use std::rc::Rc;
use itertools::Itertools;
use crate::ast::{Identifier, Expr, ExprNode};

pub type Bindings<'expr> = HashMap<Identifier, Rc<Value<'expr>>>;

#[derive(Debug, Clone)]
pub struct Unary<'expr> {
    var: &'expr Identifier,
    expr: &'expr Expr,
    bindings: Bindings<'expr>,
}

#[derive(Debug, Clone, Default)]
pub enum Value<'expr> {
    Nat(u64),
    Option(Option<Box<Value<'expr>>>),
    Ref(Rc<RefCell<Value<'expr>>>),
    #[default]
    Unit,
    Unary(Unary<'expr>),
    Exception,
}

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
            Self::Ref(cell) => write!(f, "(ref {})", cell.borrow()),
            Self::Unit => write!(f, "()"),
            Self::Unary(val) => write!(f, "{val}"),
            Self::Exception => write!(f, ":-/"),
        }
    }
}

impl Expr {
    pub fn evaluate(&self) -> Rc<Value> {
        let mut bindings = Bindings::new();
        bindings.insert(Identifier("#arg".into()), Value::Option(None).into());
        self.evaluate_impl(&mut bindings)
    }

    pub fn evaluate_arg(&self, arg: u64) -> Rc<Value> {
        let mut bindings = Bindings::new();
        bindings.insert(Identifier("#arg".into()), Value::Option(Some(Value::Nat(arg).into())).into());
        self.evaluate_impl(&mut bindings)
    }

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

    fn evaluate_impl<'expr>(&'expr self, bindings: &mut Bindings<'expr>) -> Rc<Value<'expr>> {
        let error_msg = "internal error: type mismatch passed check";
        match &self.node {
            ExprNode::Identifier(id) => {
                bindings.get(id).expect(error_msg).clone()
            },
            ExprNode::GlobalArg => bindings
                .get(&Identifier("#arg".into()))
                .expect("#arg is an always-deinfed builtin")
                .clone(),

            ExprNode::Zero => Value::Nat(0).into(),
            ExprNode::Unit => Value::Unit.into(),
            ExprNode::Some(inner) => {
                let rc = inner.evaluate_impl(bindings);
                Self::map_inner(rc, |v| Value::Option(Some(v.into())))
            },
            ExprNode::None(_) => Value::Option(None).into(),
            ExprNode::Ref(inner) => {
                let rc = inner.evaluate_impl(bindings);
                Self::map_inner(rc, |v| Value::Ref(Rc::new(v.into())))
            },
            ExprNode::Exception => Value::Exception.into(),

            ExprNode::Increment(inner) => {
                let rc = inner.evaluate_impl(bindings);
                Self::map_inner(rc, |v| match v {
                    Value::Nat(x) => Value::Nat(x.checked_add(1).expect("integer overflow")),
                    _ => panic!("{error_msg}"),
                })
            },
            ExprNode::Decrement(inner) => {
                let rc = inner.evaluate_impl(bindings);
                Self::map_inner(rc, |v| match v {
                    Value::Nat(x) => Value::Nat(x.saturating_sub(1)),
                    _ => panic!("{error_msg}"),
                })
            },
            ExprNode::UnwrapOption(inner) => {
                let rc = inner.evaluate_impl(bindings);
                Self::map_inner(rc, |v| match v {
                    Value::Option(Some(inner_v)) => *inner_v,
                    Value::Option(None) => Value::Exception,
                    _ => panic!("{error_msg}"),
                })
            },
            ExprNode::ReadRef(inner) => {
                let rc = inner.evaluate_impl(bindings);
                Self::map_inner(rc, |v| match v {
                    Value::Ref(cell) => cell.borrow().clone(),
                    _ => panic!("{error_msg}"),
                })
            },
            ExprNode::WriteRef {ref_, value} => {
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
            ExprNode::Catch {try_, catch} => {
                let try_v = try_.evaluate_impl(bindings);
                match *try_v {
                    Value::Exception => catch.evaluate_impl(bindings),
                    _ => try_v,
                }
            },

            ExprNode::Ifz {cond, then, else_} => {
                let cond_v = cond.evaluate_impl(bindings);
                match *cond_v {
                    Value::Nat(0) => then.evaluate_impl(bindings),
                    Value::Nat(_) => else_.evaluate_impl(bindings),
                    Value::Exception => cond_v,
                    _ => panic!("{error_msg}"),
                }
            },
            ExprNode::Let {var, type_: _, value, result} => {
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
            ExprNode::Unary {var, type_: _, result} => {
                let limited_bindings = self.annotation.iter()
                    .map(|id| (id.clone(), bindings.get(id).expect(error_msg).clone()))
                    .collect();
                Value::Unary(Unary{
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
                        Value::Exception => return val,
                        _ => (),
                    }
                }
                last.evaluate_impl(bindings)
            }

            ExprNode::Apply {func, arg} => {
                let func_v = func.evaluate_impl(bindings);
                match func_v.as_ref() {
                    Value::Unary(Unary{var, expr: parse_result, bindings: func_bindings}) => {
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
    }
}
