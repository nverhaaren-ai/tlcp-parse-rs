- add integer literals
- add tuples/destructuring
- add forward declaration
- add import/export, repl, prelude
- add user input
- constexpr

- tail recursion
- reference cycles
  - start by classifying whether the value produced by an expression can be part of a cycle at parse time
  - by examing types of references and bindings, build up graph of types that can refer to each other
  - identify cycles there
  - should be able to have a subset of values that could be in a cycle at runtime
  - when such a reference is reassigned, add a weak ref to what it was pointing to to a set of candidates
  - when this set becomes large enough, start building a graph of potential values. Ignore values where there is only one strong ref (follow, but do not track)
  - optimize for simple cycles, and break them by releasing the bindings
  - for a remaining graph, determine if there is anything thay is not owned by a cycle. Remove anything accessible from those from the set.
  - break cycles in what remains

- transpile
