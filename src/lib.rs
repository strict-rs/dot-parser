//! This crate is a parser for [DOT/Graphviz](https://www.graphviz.org) files.
//! The parser strictly sticks to the grammar specified
//! [here](https://www.graphviz.org/doc/info/lang.html). The main structure is
//! `Graph`, which can be built from a DOT file. The fields (and subfields) of
//! the structure coincide with rules of the grammar.


pub mod canonical;
pub mod ast;

