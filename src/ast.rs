//! This module implements an Abstract Syntax Tree for Dot graphs. The main
//! structure is `Graph`, which corresponds to the `graph` non-terminal in the
//! grammar.

use pest::iterators::Pair;
use pest::Parser;

use either::Either;
use std::collections::HashSet;
use std::error::Error;
use std::iter::FromIterator;
use std::marker::PhantomData;

use std::fmt::{Display, Formatter};

mod parser {
    use pest_derive::Parser;

    #[derive(Parser)]
    #[grammar = "parser/dot.pest"]
    pub struct DotParser;
}

use self::parser::DotParser;
use self::parser::Rule;

/// This enum type contains errors that can occur when using a DotParser. In principle, those
/// errors should never occur, as all parsing error should be caught by DotParser::parse.
/// Therefore, if such error occurs, it is a bug, probably a missing feature.
#[derive(Debug)]
pub enum ParseError<'a> {
    /// This variant represents the case where we expect one of several rules, but we actually find
    /// another.
    ExpectRule {
        /// The list of accepted `Rule`s.
        expect: Vec<Rule>,
        /// The `Rule` actually found.
        found: Rule,
    },
    /// This variant represents the case where we expect a `Pair` but none is present.
    MissingPair {
        /// The parent pair, i.e. the one that terminates too early.
        parent: Pair<'a, Rule>,
        /// The missing pair should have one of the `Rule` in `expect`.
        expect: Vec<Rule>,
    },
}

impl<'a> ParseError<'a> {
    fn expect_rule(expect: Vec<Rule>, found: Rule) -> Self {
        ParseError::ExpectRule { expect, found }
    }

    fn missing_pair(parent: Pair<'a, Rule>, expect: Vec<Rule>) -> Self {
        ParseError::MissingPair { parent, expect }
    }
}

impl Display for ParseError<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            ParseError::ExpectRule { expect, found } => {
                let expected = expect
                    .iter()
                    .fold(String::new(), |acc, r| format!("{}\"{:?}\", ", acc, r));
                write!(
                    f,
                    "Expect one rule of {}but \"{:?}\" found.",
                    expected, found
                )?;
            }
            ParseError::MissingPair { parent, expect } => {
                let mut expected = expect
                    .iter()
                    .fold(String::new(), |acc, r| format!("{}\"{:?}\", ", acc, r));
                // Removing the final ", "
                expected.pop();
                expected.pop();
                write!(
                    f,
                    "The Pair:\n{}\nterminates early. Expected one of {}.",
                    parent.as_str(),
                    expected
                )?;
            }
        }
        Ok(())
    }
}

impl Error for ParseError<'_> {}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
/// This structure is an AST for the DOT graph language.  The generic `A`
/// denotes the type of attributes. By default (and when parsing), it is
/// `(&'a str, &'a str)`, i.e. two strings, one for the key and one for the
/// value of the attribute. The library provides functions to map from one type
/// to an other.
pub struct Graph<'a, A = (&'a str, &'a str)> {
    /// Specifies if the `Graph` is strict or not. A "strict" graph must not
    /// contain the same edge multiple times. Notice that, for undirected edge,
    /// an edge from `A` to `B` and an edge from `B` to `A` are equals.
    pub strict: bool,
    /// Specifies if the `Graph` is directed.
    pub is_digraph: bool,
    /// The name of the `Graph`, if any.
    pub name: Option<String>,
    /// The statements that describe the graph.
    pub stmts: StmtList<'a, A>,
}
impl<'a, A> TryFrom<Pair<'a, Rule>> for Graph<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inner = p.clone().into_inner();
        let mut strict = false;
        let mut name = None;
        let mut pair = inner.next().ok_or(ParseError::missing_pair(
            p.clone(),
            vec![Rule::strict, Rule::digraph, Rule::graph],
        ))?;
        if let Rule::strict = pair.as_rule() {
            strict = true;
            pair = inner.next().ok_or(ParseError::missing_pair(
                p.clone(),
                vec![Rule::digraph, Rule::graph],
            ))?;
        }
        let is_digraph = match pair.as_rule() {
            Rule::digraph => true,
            Rule::graph => false,
            r => {
                return Err(ParseError::expect_rule(vec![Rule::digraph, Rule::graph], r));
            }
        };
        pair = inner.next().ok_or(ParseError::missing_pair(
            p.clone(),
            vec![Rule::ident, Rule::stmt_list],
        ))?;
        if let Rule::ident = pair.as_rule() {
            name = Some(String::from(pair.as_str()));
            pair = inner
                .next()
                .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::stmt_list]))?;
        }
        let stmts = StmtList::try_from(pair)?;
        Ok(Graph {
            strict,
            is_digraph,
            name,
            stmts,
        })
    }
}

impl<'a> TryFrom<&'a str> for Graph<'a> {
    type Error = pest::error::Error<Rule>;
    fn try_from(s: &'a str) -> Result<Self, <Self as TryFrom<&'a str>>::Error> {
        DotParser::parse(Rule::dotgraph, s).map(|mut p| match p.next() {
            None => {
                panic!("The toplevel `Pairs` is empty.")
            }
            Some(pair) => match Graph::try_from(pair) {
                Ok(g) => g,
                Err(e) => panic!("{}", e),
            },
        })
    }
}

impl<'a, A> Graph<'a, A> {
    /// Filter and map attributes. The main intended usage of this function is
    /// to convert attributes as `&'a str` into an enum, e.g.
    /// to convert `["label"="whatever", "color"="foo"]` into
    /// `[Attr::Label(whatever), Attr::Color(foo)]`.
    ///
    /// To take into account non-standard attributes, the `Attr` enum has to be
    /// provided by the user.
    pub fn filter_map<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> Graph<'a, B> {
        let new_stmts: StmtList<'a, B> = self.stmts.filter_map_attr(f);
        Graph {
            strict: self.strict,
            is_digraph: self.is_digraph,
            name: self.name,
            stmts: new_stmts,
        }
    }

    /// Returns all `NodeID`s that appear in the graph.
    fn get_node_ids(self) -> HashSet<NodeID<'a>> {
        let clone = self.stmts;
        clone.get_node_ids()
    }
}

/// A list of statements. This corresponds to the `stmt_list` non-terminal of the
/// grammar.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct StmtList<'a, A = (&'a str, &'a str)> {
    /// The list of statements.
    pub stmts: Vec<Stmt<'a, A>>,
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for StmtList<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut stmts = Vec::new();
        let mut inner = p.into_inner();
        match inner.next() {
            None => {}
            Some(stmt) => {
                let tail = inner.next().ok_or(ParseError::missing_pair(
                    stmt.clone(),
                    vec![Rule::stmt_list],
                ))?;
                let mut tail = StmtList::try_from(tail)?;
                let stmt = Stmt::try_from(stmt)?;
                stmts.push(stmt);
                stmts.append(&mut tail.stmts);
            }
        }
        Ok(StmtList { stmts })
    }
}

impl<'a, A> StmtList<'a, A> {
    fn filter_map_attr<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> StmtList<'a, B> {
        self.stmts
            .into_iter()
            .map(|stmt| stmt.filter_map_attr(f))
            .collect()
    }

    fn get_node_ids(&self) -> HashSet<NodeID<'a>> {
        let mut hs = HashSet::new();
        for stmt in self {
            hs = hs.union(&stmt.get_node_ids()).copied().collect();
        }
        hs
    }
}

impl<'a, A> IntoIterator for StmtList<'a, A> {
    type Item = Stmt<'a, A>;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.stmts.into_iter()
    }
}

impl<'a, 'b, A> IntoIterator for &'b StmtList<'a, A> {
    type Item = &'b Stmt<'a, A>;
    type IntoIter = std::slice::Iter<'b, Stmt<'a, A>>;

    fn into_iter(self) -> Self::IntoIter {
        self.stmts.iter()
    }
}

impl<'a, A> FromIterator<Stmt<'a, A>> for StmtList<'a, A> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Stmt<'a, A>>,
    {
        Self {
            stmts: iter.into_iter().collect(),
        }
    }
}

/// A statement of the graph. This corresponds to the `stmt` non-terminal of the
/// grammar.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Stmt<'a, A = (&'a str, &'a str)> {
    /// A node statement.
    NodeStmt(NodeStmt<'a, A>),
    /// An edge statement.
    EdgeStmt(EdgeStmt<'a, A>),
    /// An attribute statement.
    AttrStmt(AttrStmt<'a, A>),
    /// An alias statement.
    IDEq(String, String),
    /// A subgraph.
    Subgraph(Subgraph<'a, A>),
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for Stmt<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let inner = p
            .clone()
            .into_inner()
            .next()
            .ok_or(ParseError::missing_pair(
                p.clone(),
                vec![
                    Rule::node_stmt,
                    Rule::edge_stmt,
                    Rule::attr_stmt,
                    Rule::id_eq,
                    Rule::subgraph,
                ],
            ))?;
        match inner.as_rule() {
            Rule::node_stmt => NodeStmt::try_from(inner).map(Stmt::NodeStmt),
            Rule::edge_stmt => EdgeStmt::try_from(inner).map(Stmt::EdgeStmt),
            Rule::attr_stmt => AttrStmt::try_from(inner).map(Stmt::AttrStmt),
            Rule::id_eq => {
                let mut inners = inner.into_inner();
                let id1 = inners
                    .next()
                    .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::ident]))?
                    .as_str().into();
                let id2 = inners
                    .next()
                    .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::ident]))?
                    .as_str().into();
                Ok(Stmt::IDEq(id1, id2))
            }
            Rule::subgraph => Subgraph::try_from(inner).map(Stmt::Subgraph),
            other => {
                let error = ParseError::expect_rule(
                    vec![
                        Rule::node_stmt,
                        Rule::edge_stmt,
                        Rule::attr_stmt,
                        Rule::id_eq,
                        Rule::subgraph,
                    ],
                    other,
                );
                Err(error)
            }
        }
    }
}

impl<'a, A> Stmt<'a, A> {
    /// Convert a statement with attributes of type `A` into a statement with
    /// attributes of type `B`.
    fn filter_map_attr<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> Stmt<'a, B> {
        match self {
            Stmt::NodeStmt(node) => Stmt::NodeStmt(node.filter_map_attr(f)),
            Stmt::EdgeStmt(edge) => Stmt::EdgeStmt(edge.filter_map_attr(f)),
            Stmt::AttrStmt(attr) => Stmt::AttrStmt(attr.filter_map_attr(f)),
            Stmt::IDEq(a, b) => Stmt::IDEq(a, b),
            Stmt::Subgraph(sub) => Stmt::Subgraph(sub.filter_map_attr(f)),
        }
    }

    /// Returns true if `self` is a `NodeStmt` variant.
    pub fn is_node_stmt(&self) -> bool {
        matches!(self, Stmt::NodeStmt(_))
    }

    /// Returns `Some(&node)` if `&self` if a `&NodeStmt(node)`, and `None`
    /// otherwise.
    pub fn get_node_ref(&self) -> Option<&NodeStmt<A>> {
        if let Stmt::NodeStmt(node) = self {
            Some(node)
        } else {
            None
        }
    }

    /// Returns `Some(node)` if `self` if a `NodeStmt(node)`, and `None`
    /// otherwise.
    pub fn get_node(self) -> Option<NodeStmt<'a, A>> {
        if let Stmt::NodeStmt(node) = self {
            Some(node)
        } else {
            None
        }
    }

    /// Returns true if `self` is a `EdgeStmt` variant.
    pub fn is_edge_stmt(&self) -> bool {
        matches!(self, Stmt::EdgeStmt(_))
    }

    /// Returns `Some(&edge)` if `&self` if a `&EdgeStmt(edge)`, and `None`
    /// otherwise.
    pub fn get_edge_ref(&self) -> Option<&EdgeStmt<A>> {
        if let Stmt::EdgeStmt(edge) = self {
            Some(edge)
        } else {
            None
        }
    }

    /// Returns `Some(edge)` if `self` if a `EdgeStmt(edge)`, and `None`
    /// otherwise.
    pub fn get_edge(self) -> Option<EdgeStmt<'a, A>> {
        if let Stmt::EdgeStmt(edge) = self {
            Some(edge)
        } else {
            None
        }
    }

    /// Returns true if `self` is a `AttrStmt` variant.
    pub fn is_attr_stmt(&self) -> bool {
        matches!(self, Stmt::AttrStmt(_))
    }

    /// Returns `Some(&attr)` if `&self` if a `&AttrStmt(attr)`, and `None`
    /// otherwise.
    pub fn get_attr_ref(&self) -> Option<&AttrStmt<A>> {
        if let Stmt::AttrStmt(attr) = self {
            Some(attr)
        } else {
            None
        }
    }

    /// Returns `Some(attr)` if `self` if a `AttrStmt(attr)`, and `None`
    /// otherwise.
    pub fn get_attr(self) -> Option<AttrStmt<'a, A>> {
        if let Stmt::AttrStmt(attr) = self {
            Some(attr)
        } else {
            None
        }
    }

    /// Returns true if `self` is a `IDEq` variant.
    pub fn is_ideq_stmt(&self) -> bool {
        matches!(self, Stmt::IDEq(..))
    }

    /// Returns `Some((&id1, &id2))` if `&self` if a `&IDEq(id1, id2)` and `None`
    /// otherwise.
    pub fn get_ideq_ref(&self) -> Option<(&str, &str)> {
        if let Stmt::IDEq(id1, id2) = self {
            Some((id1, id2))
        } else {
            None
        }
    }

    /// Returns `true` if `self` is a `Subgraph` variant.
    pub fn is_subgraph(&self) -> bool {
        matches!(self, Stmt::Subgraph(..))
    }

    /// Returns all `NodeID`s that appear in this statement.
    fn get_node_ids(&self) -> HashSet<NodeID<'a>> {
        match self {
            Stmt::Subgraph(g) => g.get_node_ids(),
            Stmt::EdgeStmt(e) => e.get_node_ids(),
            Stmt::NodeStmt(n) => HashSet::from_iter([n.get_node_id()]),
            _ => HashSet::new(),
        }
    }
}

/// An attribute statement. This corresponds to the rule `attr_stmt`
/// non-terminal of the grammar.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum AttrStmt<'a, A = (&'a str, &'a str)> {
    /// An `AttrStmt` on the whole graph.
    Graph(AttrList<'a, A>),
    /// An `AttrStmt` on each nodes of the graph.
    Node(AttrList<'a, A>),
    /// An `AttrStmt` on each edges of the graph.
    Edge(AttrList<'a, A>),
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for AttrStmt<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inners = p.clone().into_inner();
        let kind = inners
            .next()
            .ok_or(ParseError::missing_pair(
                p.clone(),
                vec![Rule::graph, Rule::node, Rule::edge],
            ))?
            .as_rule();
        let attr_list_pair = inners
            .next()
            .ok_or(ParseError::missing_pair(p, vec![Rule::attr_list]))?;
        let attr = AttrList::try_from(attr_list_pair)?;
        match kind {
            Rule::graph => Ok(AttrStmt::Graph(attr)),
            Rule::node => Ok(AttrStmt::Node(attr)),
            Rule::edge => Ok(AttrStmt::Edge(attr)),
            r => Err(ParseError::expect_rule(
                vec![Rule::graph, Rule::node, Rule::edge],
                r,
            )),
        }
    }
}

impl<'a, A> AttrStmt<'a, A> {
    fn filter_map_attr<B>(self, f: &dyn Fn(A) -> Option<B>) -> AttrStmt<'a, B> {
        match self {
            AttrStmt::Graph(attr) => AttrStmt::Graph(attr.filter_map_attr(f)),
            AttrStmt::Node(attr) => AttrStmt::Node(attr.filter_map_attr(f)),
            AttrStmt::Edge(attr) => AttrStmt::Edge(attr.filter_map_attr(f)),
        }
    }
}

/// A list of `AList`s, i.e. a list of list of attributes. This (strange)
/// indirection is induced by the grammar. This structure corresponds to the
/// `attr_list` non-terminal of the grammar.
///
/// Notice methods `flatten` and `flatten_ref` to remove the indirection.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct AttrList<'a, A = (&'a str, &'a str)> {
    /// The list of `AList`s.
    pub elems: Vec<AList<'a, A>>,
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for AttrList<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut v: Vec<AList<'a, A>> = Vec::new();
        let mut inners = p.clone().into_inner();
        let alist_pair = inners
            .next()
            .ok_or(ParseError::missing_pair(p, vec![Rule::a_list]))?;
        let alist = AList::try_from(alist_pair)?;
        let mut tail = inners
            .next()
            .map(|p| {
                AttrList::try_from(p)
                    .map(|alist| alist.elems)
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        v.push(alist);
        v.append(&mut tail);

        Ok(AttrList { elems: v })
    }
}

impl<'a, A> AttrList<'a, A> {
    fn filter_map_attr<B>(self, f: &dyn Fn(A) -> Option<B>) -> AttrList<'a, B> {
        AttrList {
            elems: self
                .into_iter()
                .map(|alist| alist.filter_map_attr(f))
                .collect(),
        }
    }

    /// Flatten the nested `AList`s: returns a single `AList` that contains all
    /// attributes contained in the `AttrList`.
    pub fn flatten(self) -> AList<'a, A> {
        self.into()
    }

    /// Flatten the nested `AList`s: returns a single `AList` that contains all
    /// attributes contained in the `AttrList`.
    pub fn flatten_ref<'b>(&'b self) -> AList<'a, &'b A> {
        self.into()
    }
}

impl<'a, A> FromIterator<AList<'a, A>> for AttrList<'a, A> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = AList<'a, A>>,
    {
        Self {
            elems: iter.into_iter().map(|u| u.into_iter().collect()).collect(),
        }
    }
}

impl<'a, A> IntoIterator for AttrList<'a, A> {
    type Item = AList<'a, A>;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.elems.into_iter()
    }
}

impl<'a, 'b, A> IntoIterator for &'b AttrList<'a, A> {
    type Item = &'b AList<'a, A>;
    type IntoIter = std::slice::Iter<'b, AList<'a, A>>;

    fn into_iter(self) -> Self::IntoIter {
        self.elems.iter()
    }
}

/// A list of attributes. This corresponds to the `a_list` non-terminal of the
/// grammar.
#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Clone)]
pub struct AList<'a, A = (&'a str, &'a str)> {
    /// The attributes in the list.
    pub elems: Vec<A>,
    _p: PhantomData<&'a ()>,
}

#[cfg(feature = "display")]
impl<A> Display for AList<'_, A>
where
    A: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        for attr in &self.elems {
            write!(f, "{}; ", attr)?;
        }
        Ok(())
    }
}

impl<'a> TryFrom<Pair<'a, Rule>> for AList<'a> {
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut v = Vec::new();
        let mut inners = p.clone().into_inner();
        let id1 = inners
            .next()
            .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::ident]))?
            .as_str();
        let id2 = inners
            .next()
            .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::ident]))?
            .as_str();
        let mut tail = inners
            .next()
            .map(|p| AList::try_from(p).map(|alist| alist.elems).unwrap_or_default())
            .unwrap_or_default();
        v.push((id1, id2));
        v.append(&mut tail);

        Ok(AList {
            elems: v,
            _p: PhantomData,
        })
    }
}

impl<'a> TryFrom<Pair<'a, Rule>> for AList<'a, (String, String)> {
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut v: Vec<(String, String)> = Vec::new();
        let mut inners = p.clone().into_inner();
        let id1 = inners
            .next()
            .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::ident]))?
            .as_str().into();
        let id2 = inners
            .next()
            .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::ident]))?
            .as_str().into();
        let mut tail = inners
            .next()
            .map(|p| AList::try_from(p).map(|alist| alist.elems).unwrap_or_default())
            .unwrap_or_default();
        v.push((id1, id2));
        v.append(&mut tail);

        Ok(AList {
            elems: v,
            _p: PhantomData,
        })
    }
}

impl<'a, A> AList<'a, A> {
    pub(crate) fn filter_map_attr<B>(self, f: &dyn Fn(A) -> Option<B>) -> AList<'a, B> {
        AList {
            elems: self.into_iter().filter_map(f).collect(),
            _p: PhantomData,
        }
    }

    pub(crate) fn empty() -> Self {
        AList {
            elems: Vec::new(),
            _p: PhantomData,
        }
    }

    #[cfg(feature = "display")]
    /// Returns `true` if the list of attributes is empty
    pub(crate) fn is_empty(&self) -> bool {
        self.elems.is_empty()
    }
}

impl<'a, A> FromIterator<A> for AList<'a, A> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = A>,
    {
        Self {
            elems: iter.into_iter().collect(),
            _p: PhantomData,
        }
    }
}

impl<'a, A> IntoIterator for AList<'a, A> {
    type Item = A;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.elems.into_iter()
    }
}

impl<'a, 'b, A> IntoIterator for &'b AList<'a, A> {
    type Item = &'b A;
    type IntoIter = std::slice::Iter<'b, A>;

    fn into_iter(self) -> Self::IntoIter {
        self.elems.iter()
    }
}

impl<'a, A> From<AttrList<'a, A>> for AList<'a, A> {
    fn from(attr: AttrList<'a, A>) -> Self {
        attr.into_iter().flatten().collect()
    }
}

impl<'a, 'b, A> From<&'b AttrList<'a, A>> for AList<'a, &'b A> {
    fn from(attr: &'b AttrList<'a, A>) -> Self {
        attr.into_iter().flatten().collect()
    }
}

/// The description of an edge. This corresponds to the `edge_stmt` non-terminal
/// of the grammar.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct EdgeStmt<'a, A = (&'a str, &'a str)> {
    /// The origin of the edge.
    pub from: Either<NodeID<'a>, Subgraph<'a, A>>,
    /// The destination of the edge.
    pub next: EdgeRHS<'a, A>,
    /// The attributes of the edge.
    pub attr: Option<AttrList<'a, A>>,
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for EdgeStmt<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inners = p.clone().into_inner();
        let from_pair = inners.next().ok_or(ParseError::missing_pair(
            p.clone(),
            vec![Rule::node_id, Rule::subgraph],
        ))?;
        let rule = from_pair.as_rule();
        let from = match rule {
            Rule::node_id => Either::Left(NodeID::try_from(from_pair)?),
            Rule::subgraph => Either::Right(Subgraph::try_from(from_pair)?),
            r => {
                return Err(ParseError::expect_rule(
                    vec![Rule::node_id, Rule::subgraph],
                    r,
                ));
            }
        };
        let next = inners
            .next()
            .map(EdgeRHS::try_from)
            .transpose()?
            .ok_or(ParseError::missing_pair(p, vec![Rule::edge_rhs]))?;
        let attr = inners.next().map(AttrList::try_from).transpose()?;

        Ok(EdgeStmt { from, next, attr })
    }
}

impl<'a, A> EdgeStmt<'a, A> {
    fn filter_map_attr<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> EdgeStmt<'a, B> {
        let new_from = match self.from {
            Either::Left(node_id) => Either::Left(node_id),
            Either::Right(subgraph) => Either::Right(subgraph.filter_map_attr(f)),
        };

        let new_next = self.next.filter_map_attr(f);

        EdgeStmt {
            from: new_from,
            next: new_next,
            attr: self.attr.map(|a| a.filter_map_attr(f)),
        }
    }

    /// Flatten the EdgeStmt, i.e. removes cases where multiple EdgeRHS are in a single statement.
    fn flatten(self) -> Vec<EdgeStmt<'a, A>>
    where
        A: Clone,
    {
        let mut from = self.from;
        let mut to = self.next;
        let attr = self.attr;

        let mut v = Vec::new();

        loop {
            let next_step = EdgeStmt {
                from: from.clone(),
                next: EdgeRHS {
                    to: to.to.clone(),
                    next: None,
                },
                attr: attr.clone(),
            };
            v.push(next_step);
            match to.next {
                None => return v,
                Some(rhs) => {
                    from = to.to;
                    to = *rhs;
                }
            }
        }
    }

    fn get_node_ids(&self) -> HashSet<NodeID<'a>> {
        let mut nexts = self.next.get_node_ids();
        match &self.from {
            Either::Left(node_id) => {
                nexts.insert(*node_id);
            }
            Either::Right(subgraph) => {
                return nexts.union(&subgraph.get_node_ids()).copied().collect();
            }
        };
        nexts
    }
}

/// The Right hand side of an edge description. This corresponds to the
/// `EdgeRHS` non-terminal of the grammar.
/// Notice that the grammar allows multiple EdgeRHS in sequence, to chain edges:
/// `A -> B -> C`.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct EdgeRHS<'a, A> {
    /// The identifier of the destination of the edge.
    pub to: Either<NodeID<'a>, Subgraph<'a, A>>,
    /// A possible chained RHS.
    pub next: Option<Box<EdgeRHS<'a, A>>>,
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for EdgeRHS<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inners = p.clone().into_inner();
        let to_pair = inners.next().ok_or(ParseError::missing_pair(
            p,
            vec![Rule::node_id, Rule::subgraph],
        ))?;
        let to = match to_pair.as_rule() {
            Rule::node_id => Either::Left(NodeID::try_from(to_pair)?),
            Rule::subgraph => {
                // p is necessarily a subgraph.
                Either::Right(Subgraph::try_from(to_pair)?)
            }
            r => {
                return Err(ParseError::expect_rule(
                    vec![Rule::node_id, Rule::subgraph],
                    r,
                ));
            }
        };
        let next = inners.next().map(EdgeRHS::try_from).transpose()?.map(Box::new);
        Ok(EdgeRHS { to, next })
    }
}

impl<'a, A> EdgeRHS<'a, A> {
    fn filter_map_attr<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> EdgeRHS<'a, B> {
        let to = match self.to {
            Either::Left(node_id) => Either::Left(node_id),
            Either::Right(subgraph) => Either::Right(subgraph.filter_map_attr(f)),
        };

        let next = self.next.map(|e| Box::new(e.filter_map_attr(f)));

        EdgeRHS { to, next }
    }

    fn get_node_ids(&self) -> HashSet<NodeID<'a>> {
        let mut nexts: HashSet<NodeID<'a>> = self
            .next
            .as_ref()
            .map(|n| n.get_node_ids())
            .unwrap_or_default();
        match &self.to {
            Either::Left(node_id) => {
                nexts.insert(*node_id);
            }
            Either::Right(subgraph) => {
                return nexts.union(&subgraph.get_node_ids()).copied().collect();
            }
        };
        nexts
    }
}

/// This structure corresponds to the `node_stmt` non-terminal of the grammar.
/// It is basically a node identifier attached to some attributes.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct NodeStmt<'a, A = (&'a str, &'a str)> {
    /// The identifier of the node.
    pub node: NodeID<'a>,
    /// The possible list of attributes.
    pub attr: Option<AttrList<'a, A>>,
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for NodeStmt<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inners = p.clone().into_inner();
        let node = inners
            .next()
            .map(NodeID::try_from)
            .transpose()?
            .ok_or(ParseError::missing_pair(p, vec![Rule::node_id]))?;
        let attr = inners.next().map(AttrList::try_from).transpose()?;
        Ok(NodeStmt { node, attr })
    }
}

impl<'a, A> NodeStmt<'a, A> {
    fn filter_map_attr<B>(self, f: &dyn Fn(A) -> Option<B>) -> NodeStmt<'a, B> {
        NodeStmt {
            node: self.node,
            attr: self.attr.map(|a| a.filter_map_attr(f)),
        }
    }

    /// Get the name of the `NodeStmt`, i.e. the identifier of the
    /// `NodeID` contained in the `NodeStmt`.
    pub fn name(&self) -> &str {
        self.node.id
    }

    fn get_node_id(&self) -> NodeID<'a> {
        self.node
    }
}

/// This structure corresponds to the `node_id` non-terminal of the grammar.
/// If contains the identifier of the node, and possibly a port.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct NodeID<'a> {
    /// The identifier of the node.
    pub id: &'a str,
    /// The port of the node, if any.
    pub port: Option<Port<'a>>,
}

impl<'a> TryFrom<Pair<'a, Rule>> for NodeID<'a>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inners = p.clone().into_inner();
        let id = inners
            .next()
            .ok_or(ParseError::missing_pair(p, vec![Rule::node_id]))?
            .as_str();
        let port = inners.next().map(Port::try_from).transpose()?;
        Ok(NodeID { id, port })
    }
}

/// This enum corresponds to the `port` non-terminal of the grammar.
#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Copy, Clone)]
pub enum Port<'a> {
    /// The variant in which an ID is given, and possibly a compass point.
    ID(&'a str, Option<CompassPt>),
    /// The variant in which only a compass point is given.
    Compass(CompassPt),
}

impl<'a> TryFrom<Pair<'a, Rule>> for Port<'a>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inners = p.clone().into_inner();
        let inner = inners.next().ok_or(ParseError::missing_pair(
            p,
            vec![Rule::compass_pt, Rule::ident],
        ))?;
        match inner.as_rule() {
            Rule::compass_pt => Ok(Port::Compass(CompassPt::try_from(inner)?)),
            Rule::ident => {
                let opt_comp = inners.next().map(|p| CompassPt::try_from(p)).transpose()?;
                Ok(Port::ID(inner.as_str(), opt_comp))
            }
            r => Err(ParseError::expect_rule(
                vec![Rule::compass_pt, Rule::ident],
                r,
            )),
        }
    }
}

#[cfg(feature = "display")]
impl Display for Port<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Port::ID(name, Some(cpss)) => {
                write!(f, ": {name} : {cpss}")
            }
            Port::ID(name, None) => {
                write!(f, ": {name}")
            }
            Port::Compass(cpss) => {
                write!(f, ": {}", cpss)
            }
        }
    }
}

/// A subgraph. This corresponds to the `subgraph` non-terminal of the grammar.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Subgraph<'a, A = (&'a str, &'a str)> {
    /// The (optional) identifier of the subgraph.
    pub id: Option<&'a str>,
    /// The statements that describe the subgraph.
    pub stmts: StmtList<'a, A>,
}

impl<'a, A> TryFrom<Pair<'a, Rule>> for Subgraph<'a, A>
where
    AList<'a, A>: TryFrom<Pair<'a, Rule>, Error = ParseError<'a>>
{
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        let mut inners = p.clone().into_inner();
        let mut inner = inners.next().ok_or(ParseError::missing_pair(
            p.clone(),
            vec![Rule::ident, Rule::stmt_list],
        ))?;
        let id = if let Rule::ident = inner.as_rule() {
            let id_str = inner.as_str();
            inner = inners
                .next()
                .ok_or(ParseError::missing_pair(p.clone(), vec![Rule::stmt_list]))?;
            Some(id_str)
        } else {
            None
        };
        let stmts = StmtList::try_from(inner)?;
        Ok(Subgraph { id, stmts })
    }
}

impl<'a, A> Subgraph<'a, A> {
    fn filter_map_attr<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> Subgraph<'a, B> {
        Subgraph {
            id: self.id,
            stmts: self
                .stmts
                .into_iter()
                .map(|stmt| stmt.filter_map_attr(f))
                .collect(),
        }
    }

    fn into_graph(self, strict: bool, is_digraph: bool) -> Graph<'a, A> {
        Graph {
            strict,
            is_digraph,
            name: self.id.map(String::from),
            stmts: self.stmts,
        }
    }

    fn get_node_ids(&self) -> HashSet<NodeID<'a>> {
        self.stmts.get_node_ids()
    }
}

/// An enum that corresponds to the `compass_pt` non-terminal of the grammar.
#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Copy, Clone)]
pub enum CompassPt {
    /// A North orientation
    N,
    /// A North-East orientation
    NE,
    /// An East orientation
    E,
    /// A South-East orientation
    SE,
    /// A South orientation
    S,
    /// A South-West orientation
    SW,
    /// A West orientation
    W,
    /// A North-West orientation
    NW,
    /// A Central orientation
    C,
    /// An unspecified orientation
    Underscore,
}

#[cfg(feature = "display")]
impl Display for CompassPt {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            CompassPt::N => write!(f, "n"),
            CompassPt::NE => write!(f, "ne"),
            CompassPt::E => write!(f, "e"),
            CompassPt::SE => write!(f, "se"),
            CompassPt::S => write!(f, "s"),
            CompassPt::SW => write!(f, "sw"),
            CompassPt::W => write!(f, "w"),
            CompassPt::NW => write!(f, "nw"),
            CompassPt::C => write!(f, "c"),
            CompassPt::Underscore => write!(f, "_"),
        }
    }
}

impl<'a> TryFrom<Pair<'a, Rule>> for CompassPt { 
    type Error = ParseError<'a>;
    fn try_from(p: Pair<'a, Rule>) -> Result<Self, ParseError<'a>> {
        match p
            .clone()
            .into_inner()
            .next()
            .ok_or(ParseError::missing_pair(
                p,
                vec![
                    Rule::n,
                    Rule::ne,
                    Rule::e,
                    Rule::se,
                    Rule::s,
                    Rule::sw,
                    Rule::w,
                    Rule::nw,
                    Rule::c,
                    Rule::underscore,
                ],
            ))?
            .as_rule()
        {
            Rule::n => Ok(CompassPt::N),
            Rule::ne => Ok(CompassPt::NE),
            Rule::e => Ok(CompassPt::E),
            Rule::se => Ok(CompassPt::SE),
            Rule::s => Ok(CompassPt::S),
            Rule::sw => Ok(CompassPt::SW),
            Rule::w => Ok(CompassPt::W),
            Rule::nw => Ok(CompassPt::NW),
            Rule::c => Ok(CompassPt::C),
            Rule::underscore => Ok(CompassPt::Underscore),
            r => Err(ParseError::expect_rule(
                vec![
                    Rule::n,
                    Rule::ne,
                    Rule::e,
                    Rule::se,
                    Rule::s,
                    Rule::sw,
                    Rule::w,
                    Rule::nw,
                    Rule::c,
                    Rule::underscore,
                ],
                r,
            )),
        }
    }
}

pub mod subgraph_free {
    //! This module represents a flat graph, i.e. a graph without subgraph.
    //! To flatten the graph, existing subgraphs are transformed into their individual nodes: e.g.
    //! the statement `a -> { b c }` is transformed into two statements: `a -> b` and `a -> c`.
    //! Edge attributes are copied: therefore, a graph can be flattened only if the attribute type
    //! `A` implements `Copy`.
    pub use crate::ast::AList;
    pub use crate::ast::AttrList;
    pub use crate::ast::AttrStmt;
    pub use crate::ast::NodeID;
    pub use crate::ast::NodeStmt;
    pub use crate::ast::Port;
    use either::Either;
    use std::collections::HashSet;

    /// A graph, very similar to Ast::Graph, but can not contain subgraphs.
    pub struct Graph<'a, A> {
        /// Specifies if the `Graph` is strict or not. A "strict" graph must not
        /// contain the same edge multiple times. Notice that, for undirected edge,
        /// an edge from `A` to `B` and an edge from `B` to `A` are equals.
        pub strict: bool,
        /// Specifies if the `Graph` is directed.
        pub is_digraph: bool,
        /// The name of the `Graph`, if any.
        pub name: Option<String>,
        /// The statements that describe the graph.
        pub stmts: StmtList<'a, A>,
    }

    impl<'a, A> Graph<'a, A> {
        /// Filter and map attributes. The main intended usage of this function is
        /// to convert attributes as `&'a str` into an enum, e.g.
        /// to convert `["label"="whatever", "color"="foo"]` into
        /// `[Attr::Label(whatever), Attr::Color(foo)]`.
        ///
        /// To take into account non-standard attributes, the `Attr` enum has to be
        /// provided by the user.
        pub fn filter_map<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> Graph<'a, B> {
            let new_stmts: StmtList<'a, B> = self.stmts.filter_map_attr(f);
            Graph {
                strict: self.strict,
                is_digraph: self.is_digraph,
                name: self.name,
                stmts: new_stmts,
            }
        }
    }

    impl<'a, A> From<crate::ast::Graph<'a, A>> for Graph<'a, A>
    where
        A: Clone,
    {
        fn from(g: crate::ast::Graph<'a, A>) -> Self {
            Graph {
                strict: g.strict,
                is_digraph: g.is_digraph,
                name: g.name,
                stmts: g.stmts.into(),
            }
        }
    }

    /// A list of statements. This corresponds to the `stmt_list` non-terminal of the
    /// grammar.
    #[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
    pub struct StmtList<'a, A> {
        /// The list of statements.
        pub stmts: Vec<Stmt<'a, A>>,
    }

    impl<'a, A> StmtList<'a, A> {
        fn filter_map_attr<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> StmtList<'a, B> {
            self.stmts
                .into_iter()
                .map(|stmt| stmt.filter_map_attr(f))
                .collect()
        }
    }

    impl<'a, A> IntoIterator for StmtList<'a, A> {
        type Item = Stmt<'a, A>;
        type IntoIter = std::vec::IntoIter<Self::Item>;

        fn into_iter(self) -> Self::IntoIter {
            self.stmts.into_iter()
        }
    }

    impl<'a, 'b, A> IntoIterator for &'b StmtList<'a, A> {
        type Item = &'b Stmt<'a, A>;
        type IntoIter = std::slice::Iter<'b, Stmt<'a, A>>;

        fn into_iter(self) -> Self::IntoIter {
            self.stmts.iter()
        }
    }

    impl<'a, A> FromIterator<Stmt<'a, A>> for StmtList<'a, A> {
        fn from_iter<T>(iter: T) -> Self
        where
            T: IntoIterator<Item = Stmt<'a, A>>,
        {
            Self {
                stmts: iter.into_iter().collect(),
            }
        }
    }

    impl<'a, A> From<crate::ast::StmtList<'a, A>> for StmtList<'a, A>
    where
        A: Clone,
    {
        fn from(stmts: crate::ast::StmtList<'a, A>) -> Self {
            let mut v = Vec::new();
            for stmt in stmts {
                match stmt {
                    crate::ast::Stmt::NodeStmt(n) => {
                        v.push(Stmt::NodeStmt(n));
                    }
                    crate::ast::Stmt::EdgeStmt(e) => {
                        let edges: Vec<EdgeStmt<'a, A>> = e.into();
                        for stmt in edges {
                            v.push(Stmt::EdgeStmt(stmt));
                        }
                    }
                    crate::ast::Stmt::AttrStmt(a) => {
                        v.push(Stmt::AttrStmt(a));
                    }
                    crate::ast::Stmt::IDEq(s1, s2) => {
                        v.push(Stmt::IDEq(s1, s2));
                    }
                    crate::ast::Stmt::Subgraph(graph) => {
                        let stmts: StmtList<'a, A> = graph.stmts.into();
                        for stmt in stmts {
                            v.push(stmt)
                        }
                    }
                }
            }
            Self { stmts: v }
        }
    }

    /// A statement of the graph. This corresponds to the `stmt` non-terminal of the
    /// grammar.
    #[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
    pub enum Stmt<'a, A> {
        /// A node statement.
        NodeStmt(NodeStmt<'a, A>),
        /// An edge statement.
        EdgeStmt(EdgeStmt<'a, A>),
        /// An attribute statement.
        AttrStmt(AttrStmt<'a, A>),
        /// An alias statement.
        IDEq(String, String),
    }

    impl<'a, A> Stmt<'a, A> {
        /// Convert a statement with attributes of type `A` into a statement with
        /// attributes of type `B`.
        fn filter_map_attr<B>(self, f: &'a dyn Fn(A) -> Option<B>) -> Stmt<'a, B> {
            match self {
                Stmt::NodeStmt(node) => Stmt::NodeStmt(node.filter_map_attr(f)),
                Stmt::EdgeStmt(edge) => Stmt::EdgeStmt(edge.filter_map_attr(f)),
                Stmt::AttrStmt(attr) => Stmt::AttrStmt(attr.filter_map_attr(f)),
                Stmt::IDEq(a, b) => Stmt::IDEq(a, b),
            }
        }

        /// Returns true if `self` is a `NodeStmt` variant.
        pub fn is_node_stmt(&self) -> bool {
            matches!(self, Stmt::NodeStmt(_))
        }

        /// Returns `Some(&node)` if `&self` if a `&NodeStmt(node)`, and `None`
        /// otherwise.
        pub fn get_node_ref(&self) -> Option<&NodeStmt<A>> {
            if let Stmt::NodeStmt(node) = self {
                Some(node)
            } else {
                None
            }
        }

        /// Returns `Some(node)` if `self` if a `NodeStmt(node)`, and `None`
        /// otherwise.
        pub fn get_node(self) -> Option<NodeStmt<'a, A>> {
            if let Stmt::NodeStmt(node) = self {
                Some(node)
            } else {
                None
            }
        }

        /// Returns true if `self` is a `EdgeStmt` variant.
        pub fn is_edge_stmt(&self) -> bool {
            matches!(self, Stmt::EdgeStmt(_))
        }

        /// Returns `Some(&edge)` if `&self` if a `&EdgeStmt(edge)`, and `None`
        /// otherwise.
        pub fn get_edge_ref(&self) -> Option<&EdgeStmt<A>> {
            if let Stmt::EdgeStmt(edge) = self {
                Some(edge)
            } else {
                None
            }
        }

        /// Returns `Some(edge)` if `self` if a `EdgeStmt(edge)`, and `None`
        /// otherwise.
        pub fn get_edge(self) -> Option<EdgeStmt<'a, A>> {
            if let Stmt::EdgeStmt(edge) = self {
                Some(edge)
            } else {
                None
            }
        }

        /// Returns true if `self` is a `AttrStmt` variant.
        pub fn is_attr_stmt(&self) -> bool {
            matches!(self, Stmt::AttrStmt(_))
        }

        /// Returns `Some(&attr)` if `&self` if a `&AttrStmt(attr)`, and `None`
        /// otherwise.
        pub fn get_attr_ref(&self) -> Option<&AttrStmt<A>> {
            if let Stmt::AttrStmt(attr) = self {
                Some(attr)
            } else {
                None
            }
        }

        /// Returns `Some(attr)` if `self` if a `AttrStmt(attr)`, and `None`
        /// otherwise.
        pub fn get_attr(self) -> Option<AttrStmt<'a, A>> {
            if let Stmt::AttrStmt(attr) = self {
                Some(attr)
            } else {
                None
            }
        }

        /// Returns true if `self` is a `IDEq` variant.
        pub fn is_ideq_stmt(&self) -> bool {
            matches!(self, Stmt::IDEq(..))
        }

        /// Returns `Some((&id1, &id2))` if `&self` if a `&IDEq(id1, id2)` and `None`
        /// otherwise.
        pub fn get_ideq_ref(&self) -> Option<(&str, &str)> {
            if let Stmt::IDEq(id1, id2) = self {
                Some((id1, id2))
            } else {
                None
            }
        }
    }

    /// The description of an edge. This corresponds to the `edge_stmt` non-terminal
    /// of the grammar.
    #[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
    pub struct EdgeStmt<'a, A> {
        /// The origin of the edge.
        pub from: NodeID<'a>,
        /// The destination of the edge.
        pub next: EdgeRHS<'a>,
        /// The attributes of the edge.
        pub attr: Option<AttrList<'a, A>>,
    }

    impl<'a, A> EdgeStmt<'a, A> {
        fn filter_map_attr<B>(self, f: &dyn Fn(A) -> Option<B>) -> EdgeStmt<'a, B> {
            EdgeStmt {
                from: self.from,
                next: self.next,
                attr: self.attr.map(|a| a.filter_map_attr(f)),
            }
        }
    }

    impl<'a, A> From<crate::ast::EdgeStmt<'a, A>> for Vec<EdgeStmt<'a, A>>
    where
        A: Clone,
    {
        fn from(edge: crate::ast::EdgeStmt<'a, A>) -> Vec<EdgeStmt<'a, A>> {
            let edges = edge.flatten();
            let mut v = Vec::new();

            for edge in edges {
                // `edge` has just one destination (`edge.next.next` is `None`), as it comes from a
                // "flattened" set of edges.
                let from = edge.from;
                let to = edge.next.to;
                let attr = edge.attr;

                let from_ids = match from {
                    Either::Left(node_from) => HashSet::from_iter([node_from]),
                    Either::Right(subgraph) => subgraph.into_graph(false, false).get_node_ids(),
                };

                let to_ids = match to {
                    Either::Left(node_from) => HashSet::from_iter([node_from]),
                    Either::Right(subgraph) => subgraph.into_graph(false, false).get_node_ids(),
                };

                for from in from_ids {
                    for to in &to_ids {
                        v.push(EdgeStmt {
                            from,
                            next: EdgeRHS {
                                to: *to,
                                next: None,
                            },
                            attr: attr.clone(),
                        });
                    }
                }
            }
            v
        }
    }

    /// The Right hand side of an edge description. This corresponds to the
    /// `EdgeRHS` non-terminal of the grammar.
    /// Notice that the grammar allows multiple EdgeRHS in sequence, to chain edges:
    /// `A -> B -> C`.
    /// Notice that, contrary to Ast::EdgeRHS, Ast::FlatGraph::EdgeRHS can not contain a subgraph.
    #[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
    pub struct EdgeRHS<'a> {
        /// The identifier of the destination of the edge.
        pub to: NodeID<'a>,
        /// A possible chained RHS.
        pub next: Option<Box<EdgeRHS<'a>>>,
    }
}
