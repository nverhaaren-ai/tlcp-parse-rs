use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt::{Debug, Display, Formatter};
use std::ops::Deref;
use std::rc::Rc;
use itertools::Itertools;
use crate::{Annotation, Unary, Value};
use crate::value::Bindings;

pub type FormattingContext<'expr, A> = HashSet<*const Rc<RefCell<Value<'expr, A>>>>;

pub struct ContextWrapped<'expr, 'v, T, A: Annotation> {
    contents: T,
    context: &'v RefCell<FormattingContext<'expr, A>>,
}

impl<'expr, 'v, T, A: Annotation> ContextWrapped<'expr, 'v, T, A> {
    pub fn new(contents: T, context: &'v RefCell<FormattingContext<'expr, A>>) -> Self {
        Self {contents, context}
    }
}


// Display

impl<'expr, 'v, A: Annotation> Display for ContextWrapped<'expr, 'v, &'v Unary<'expr, A>, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        if !self.contents.bindings.is_empty() {
            let mut items: Vec<_> = self.contents.bindings.iter().collect();
            items.sort_by_key(|(id, _)| *id);
            let bindings_str = items
                .iter()
                .map(|(id, val)| format!(
                    "{id} <- {}", ContextWrapped{contents: val.as_ref(), context: self.context}))
                .join("; ");

            write!(f, "{{{} . {} [{bindings_str}]}}", self.contents.var, self.contents.term)
        } else {
            write!(f, "{{{} . {}}}", self.contents.var, self.contents.term)
        }
    }
}

impl<'expr, 'v, A: Annotation> Display for ContextWrapped<'expr, 'v, &'v Value<'expr, A>, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self.contents {
            Value::Nat(x) => write!(f, "{x}"),
            Value::Option(Some(val)) => write!(
                f, "(SOME {})", ContextWrapped{contents: val.as_ref(), context: self.context}),
            Value::Option(None) => write!(f, "NONE"),
            Value::Ref(cell) => {
                let as_ptr: *const _ = cell;
                if self.context.borrow_mut().insert(as_ptr) {
                    write!(f, "(ref [{:#x}] {})", as_ptr as usize, ContextWrapped{
                        contents: cell.as_ref().borrow().deref(), context: self.context})
                } else {
                    write!(f, "(ref [{:#x}])", as_ptr as usize)
                }
            },
            Value::Unit => write!(f, "()"),
            Value::Unary(val) => write!(
                f, "{}", ContextWrapped{contents: val, context: self.context}),
            Value::Exception => write!(f, ":-/"),
        }
    }
}

// Debug

impl<'expr, 'v, A: Annotation> Debug for ContextWrapped<'expr, 'v, &'v Bindings<'expr, A>, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.contents
                .iter()
                .map(|(k, v)|
                    (k, ContextWrapped{contents: v.as_ref(), context: &self.context})))
            .finish()
    }
}

impl<'expr, 'v, A: Annotation> Debug for ContextWrapped<'expr, 'v, &'v Unary<'expr, A>, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Unary")
            .field("var", &self.contents.var)
            .field("term", &self.contents.term)
            .field("bindings", &ContextWrapped::new(
                &self.contents.bindings, &self.context))
            .finish()
    }
}

impl<A: Annotation> Debug for Unary<'_, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let context: FormattingContext<'_, A> = FormattingContext::new();
        let context: RefCell<_> = context.into();
        Debug::fmt(&ContextWrapped::new(self, &context), f)
    }
}

impl<'expr, 'v, A: Annotation> Debug for ContextWrapped<'expr, 'v, &'v Value<'expr, A>, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self.contents {
            // Require wrapping
            Value::Option(Some(val)) =>
                f.debug_tuple("Option")
                    .field(&Some(ContextWrapped::new(val.as_ref(), self.context)))
                    .finish(),
            Value::Ref(cell) => {
                let as_ptr: *const _ = cell;
                if self.context.borrow_mut().insert(as_ptr) {
                    f.debug_struct(format!("RefCell [{:#x}]", as_ptr as usize).as_str())
                        .field("value", &ContextWrapped::new(
                            cell.as_ref().borrow().deref(), self.context))
                        .finish()
                } else {
                    write!(f, "RefCell [{:#x}]", as_ptr as usize)
                }
            },
            Value::Unary(val) =>
                f.debug_tuple("Unary")
                    .field(&ContextWrapped::new(val, self.context))
                    .finish(),
            // Do not require wrapping
            Value::Nat(x) => f.debug_tuple("Nat").field(x).finish(),
            Value::Option(inner) => f.debug_tuple("Option")
                .field(inner)
                .finish(),
            Value::Unit => write!(f, "Unit"),
            Value::Exception => write!(f, "Exception"),
        }
    }
}

impl<A: Annotation> Debug for Value<'_, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let context: FormattingContext<'_, A> = FormattingContext::new();
        let context: RefCell<_> = context.into();
        Debug::fmt(&ContextWrapped::new(self, &context), f)
    }
}
