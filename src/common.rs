use std::mem;
use std::rc::Rc;

pub trait RcUtils<T: Clone + Default, E> {
    fn try_map_inner(this: Self, f: impl FnOnce(T) -> Result<T, E>) -> Result<Self, E> where Self: Sized;
}

impl<T: Clone + Default, E> RcUtils<T, E> for Rc<T> {
    fn try_map_inner(mut this: Self, f: impl FnOnce(T) -> Result<T, E>) -> Result<Self, E> {
        let contents = Rc::make_mut(&mut this);
        let inner_v = mem::take(contents);
        *contents = f(inner_v)?;
        Ok(this)
    }
}
