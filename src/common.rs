use std::convert::Infallible;
use std::mem;
use std::rc::Rc;

pub trait RcUtils<T: Default + Clone> {
    fn map_inner(this: Self, f: impl FnOnce(T) -> T) -> Self where Self: Sized;
    fn try_map_inner<E>(this: Self, f: impl FnOnce(T) -> Result<T, E>)
        -> Result<Self, E> where Self: Sized;
}

impl<T: Default + Clone> RcUtils<T> for Rc<T> {
    fn map_inner(this: Self, f: impl FnOnce(T) -> T) -> Self where Self: Sized {
        Self::try_map_inner::<Infallible>(this, |t| Ok(f(t))).expect("infallible")
    }

    fn try_map_inner<E>(mut this: Self, f: impl FnOnce(T) -> Result<T, E>) -> Result<Self, E> {
        let contents = Rc::make_mut(&mut this);
        let inner_v = mem::take(contents);
        *contents = f(inner_v)?;
        Ok(this)
    }
}
