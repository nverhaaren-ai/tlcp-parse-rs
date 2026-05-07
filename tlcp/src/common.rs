use std::collections::VecDeque;
use std::convert::Infallible;
use std::fmt::{Debug, Formatter};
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

pub fn type_panic() -> ! {
    panic!("internal error: type mismatch passed check")
}

pub struct AbridgedDebugDeque<'deque, T> {
    deque: &'deque VecDeque<T>,
    max_end: usize,
}

impl<'deque, T> AbridgedDebugDeque<'deque, T> {
    pub fn new(deque: &'deque VecDeque<T>, max_end: usize) -> Self {
        Self {deque, max_end}
    }
}

struct QuoteString(String);

impl Debug for QuoteString {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        // Intentionally not using Debug on the string, that's what makes it a quote.
        write!(f, "{}", self.0)
    }
}

struct QuoteStr<'a>(&'a str);

impl Debug for QuoteStr<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        // Intentionally not using Debug on the string, that's what makes it a quote.
        write!(f, "{}", self.0)
    }
}

impl<T: Debug> Debug for AbridgedDebugDeque<'_, T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        if self.deque.len() <= 2 * self.max_end {
            return Debug::fmt(self.deque, f);
        }
        f.debug_list()
            .entry(&QuoteString(format!("<len = {}; abridged>", self.deque.len())))
            .entries(self.deque.iter().take(self.max_end))
            .entry(&QuoteStr("..."))
            .entries(self.deque.iter().rev().take(self.max_end).rev())
            .finish()
    }
}
