//! This modules implement "Canonical graphs". This is motivated by the fact
//! that graphs parsed naively may be difficult to work with, from a programming
//! viewpoint: typically, `attr_list` in the grammar are defined as
//! "[ID = ID, ...][ID = ID, ...]". Therefore, we may want to flatten such
//! structures. This is done in the `canonical` module.
//!
//! The main structure of the module is `Graph`, which implements such a flatten
//! graph.

use std::collections::HashMap;
use std::ops::AddAssign;

#[cfg(feature = "display")]
use std::fmt::{Display, Formatter};

use crate::ast::subgraph_free::{
    AList, AttrStmt as AstAttrStmt, EdgeStmt, Graph as AstGraph, NodeID, NodeStmt, Port, Stmt,
};

/// A `Graph` is a structure that can be created from a regular
/// `Graph`, but that is more friendly to work with. For instance, in a `Graph`,
/// attributes are most often given as a list of list of `Attr`, while in a
/// `Graph`, the lists are flatten.
#[derive(Debug, Clone)]
pub struct Graph<'a, A> {
    /// Specifies if the `Graph` is strict or not. A "strict" graph must not
    /// contain the same edge multiple times. Notice that, for undirected edge,
    /// an edge from `A` to `B` and an edge from `B` to `A` are equals.
    pub strict: bool,
    /// Specifies if the `Graph` is directed.
    pub is_digraph: bool,
    /// The name of the `Graph`, if any.
    pub name: Option<&'a str>,
    /// The global attributes of the graph.
    pub attr: Vec<AttrStmt<A>>,
    /// The nodes of the graph.
    pub nodes: NodeSet<'a, A>,
    /// The edges of the graph.
    pub edges: EdgeSet<'a, A>,
}

#[cfg(feature = "display")]
impl<A> Display for Graph<'_, A>
where
    A: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        if self.strict {
            write!(f, "strict ")?;
        }
        if self.is_digraph {
            write!(f, "digraph ")?;
        } else {
            write!(f, "graph ")?;
        }
        if let Some(name) = self.name {
            write!(f, "{}", name)?;
        }

        write!(f, "{{\n")?;
        for stmt in &self.attr {
            write!(f, "{}\n", stmt)?;
        }

        write!(f, "{}", self.nodes)?;
        write!(f, "{}", self.edges)?;
        write!(f, "}}\n")?;

        Result::Ok(())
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
    pub fn filter_map<F, B>(self, f: F) -> Graph<'a, B>
    where
        F: Fn(A) -> Option<B>,
    {
        let new_attr = self
            .attr
            .into_iter()
            .filter_map(|attr_stmt| attr_stmt.filter_map(&f))
            .collect();
        let new_nodes = self.nodes.map(&f);
        let new_edges = self.edges.map(&f);

        Graph {
            strict: self.strict,
            is_digraph: self.is_digraph,
            name: self.name,
            attr: new_attr,
            nodes: new_nodes,
            edges: new_edges,
        }
    }
}

impl<'a, A, G> From<G> for Graph<'a, A>
where
    G: Into<AstGraph<'a, A>>,
    A: Clone,
{
    fn from(graph: G) -> Self {
        let graph = graph.into();
        let mut attrs: Vec<AstAttrStmt<_>> = Vec::new();
        let mut nodes = Vec::new();
        let mut edges = Vec::new();

        for stmt in graph.stmts {
            match stmt {
                Stmt::NodeStmt(node) => nodes.push(node),
                Stmt::EdgeStmt(edge) => edges.push(edge),
                Stmt::AttrStmt(attr) => attrs.push(attr),
                _ => unimplemented!(),
            }
        }

        let mut nodes: NodeSet<A> = nodes.into();
        let edges: EdgeSet<A> = (edges, &mut nodes).into();
        let attr: Vec<AttrStmt<A>> = attrs
            .into_iter()
            .map(|stmt: AstAttrStmt<_>| {
                let attr_l: Vec<AttrStmt<A>> = stmt.into();
                attr_l
            })
            .flatten()
            .collect();

        Graph {
            strict: graph.strict,
            is_digraph: graph.is_digraph,
            name: graph.name,
            attr,
            nodes,
            edges,
        }
    }
}

#[cfg(feature = "petgraph")]
use petgraph::graph::Graph as PetGraph;
#[cfg(feature = "petgraph")]
impl<'a, A> Into<PetGraph<Node<'a, A>, AList<'a, A>>> for Graph<'a, A> {
    fn into(self) -> PetGraph<Node<'a, A>, AList<'a, A>> {
        let mut graph = PetGraph::new();
        let mut node_indices = HashMap::new();
        for node in self.nodes.set {
            let ni = graph.add_node(node.1);
            node_indices.insert(node.0, ni);
        }
        for edge in self.edges.set {
            let from_ni = node_indices.get(&edge.from).unwrap();
            let to_ni = node_indices.get(&edge.to).unwrap();
            graph.add_edge(*from_ni, *to_ni, edge.attr);
        }
        graph
    }
}

/// A single node of the graph.
#[derive(Debug, Clone)]
pub struct Node<'a, A> {
    /// The identifier of the node.
    pub id: String,
    /// The port of the node.
    pub port: Option<Port<'a>>,
    /// The attributes that apply to this node.
    pub attr: AList<'a, A>,
}

impl<'a, A> From<NodeStmt<'a, A>> for Node<'a, A> {
    fn from(stmt: NodeStmt<'a, A>) -> Self {
        Node {
            id: stmt.node.id.to_string(),
            port: stmt.node.port,
            attr: stmt.attr.map(|list| list.into()).unwrap_or(AList::empty()),
        }
    }
}

impl<'a, A> From<&NodeID<'a>> for Node<'a, A> {
    fn from(node: &NodeID<'a>) -> Self {
        Node {
            id: node.id.to_string(),
            port: node.port,
            attr: AList::empty(),
        }
    }
}

impl<'a, A> Node<'a, A> {
    fn map<F, B>(self, f: F) -> Node<'a, B>
    where
        F: Fn(A) -> Option<B>,
    {
        Node {
            id: self.id,
            port: self.port,
            attr: self.attr.filter_map_attr(&f),
        }
    }
}

#[cfg(feature = "display")]
impl<A> Display for Node<'_, A>
where
    A: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "\"{}\" ", self.id)?;
        if let Some(port) = self.port {
            write!(f, "{}", port)?;
        }
        if !self.attr.is_empty() {
            write!(f, "[{}]", self.attr)?;
        }

        Ok(())
    }
}

/// A set of `Node`s.
#[derive(Debug, Clone)]
pub struct NodeSet<'a, A> {
    /// The set of nodes in the NodeSet. They are indexed by their identifier.
    /// Note that this field being public is experimental.
    pub set: HashMap<String, Node<'a, A>>,
}

impl<'a, A> NodeSet<'a, A> {
    fn insert_if_absent<'b>(&'b mut self, id: String, or: Node<'a, A>) {
        // TODO: clarify what happens if id != or.id
        if let None = self.set.get(&id) {
            self.set.insert(id, or);
        }
    }

    fn map<F, B>(self, f: F) -> NodeSet<'a, B>
    where
        F: Fn(A) -> Option<B>,
    {
        let new_set = self
            .set
            .into_iter()
            .map(|(name, node)| (name, node.map(&f)))
            .collect();
        NodeSet { set: new_set }
    }
}

impl<'a, A, I> From<I> for NodeSet<'a, A>
where
    I: IntoIterator<Item = NodeStmt<'a, A>>,
{
    fn from(nodes: I) -> Self {
        let set: HashMap<_, _> = nodes
            .into_iter()
            .map(|node| (node.node.id.to_string(), node.into()))
            .collect();
        NodeSet { set }
    }
}

#[cfg(feature = "display")]
impl<A> Display for NodeSet<'_, A>
where
    A: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        for (_, node) in &self.set {
            write!(f, "{}\n", node)?;
        }

        Ok(())
    }
}

/// A set of `Edge`s.
#[derive(Debug, Clone)]
pub struct EdgeSet<'a, A> {
    /// `Edge`s of the set.
    pub set: Vec<Edge<'a, A>>,
}

impl<'a, A> EdgeSet<'a, A> {
    fn empty() -> Self {
        Self { set: Vec::new() }
    }

    fn map<F, B>(self, f: F) -> EdgeSet<'a, B>
    where
        F: Fn(A) -> Option<B>,
    {
        let new_set = self.set.into_iter().map(|edge| edge.map(&f)).collect();
        EdgeSet { set: new_set }
    }
}

impl<'a, A> AddAssign for EdgeSet<'a, A> {
    fn add_assign(&mut self, mut rhs: Self) {
        self.set.append(&mut rhs.set)
    }
}

#[cfg(feature = "display")]
impl<A> Display for EdgeSet<'_, A>
where
    A: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        for edge in &self.set {
            write!(f, "{}\n", edge)?;
        }
        Ok(())
    }
}

/// A single edge of the graph.
// TODO: replace Strings by a reference to the relevant NodeID
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Edge<'a, A> {
    /// The name of the origin of the edge.
    pub from: String,
    /// The name of the destination of the edge.
    pub to: String,
    /// A list of attributes that apply to this specific edge.
    pub attr: AList<'a, A>,
}

#[cfg(feature = "display")]
impl<A> Display for Edge<'_, A>
where
    A: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "\"{}\" -> \"{}\" [{}]", self.from, self.to, self.attr)
    }
}

impl<'a, A> Edge<'a, A> {
    fn map<F, B>(self, f: F) -> Edge<'a, B>
    where
        F: Fn(A) -> Option<B>,
    {
        Edge {
            from: self.from,
            to: self.to,
            attr: self.attr.filter_map_attr(&f),
        }
    }
}

impl<'a, A> From<(EdgeStmt<'a, A>, &mut NodeSet<'a, A>)> for EdgeSet<'a, A>
where
    A: Clone,
{
    fn from(tuple: (EdgeStmt<'a, A>, &mut NodeSet<'a, A>)) -> Self {
        let (stmt, nodes) = tuple;
        let mut from = stmt.from;
        let mut rhs = stmt.next;
        let mut set = Vec::new();
        let attr = stmt.attr.map(|list| list.into()).unwrap_or(AList::empty());

        loop {
            let to = rhs.to;
            let from_id = from.id;
            let to_id = to.id;

            nodes.insert_if_absent(from.id.to_string(), (&from).into());
            nodes.insert_if_absent(to.id.to_string(), (&to).into());

            let edge = Edge {
                from: from_id.to_string(),
                to: to_id.to_string(),
                attr: attr.clone(),
            };

            set.push(edge);

            if let None = rhs.next {
                return EdgeSet { set };
            }
            from = to;
            rhs = *(rhs.next.unwrap());
        }
    }
}

impl<'a, A, I> From<(I, &mut NodeSet<'a, A>)> for EdgeSet<'a, A>
where
    I: IntoIterator<Item = EdgeStmt<'a, A>>,
    A: Clone,
{
    fn from(tuple: (I, &mut NodeSet<'a, A>)) -> Self {
        let (stmts, nodes) = tuple;
        let mut set = EdgeSet::empty();
        for stmt in stmts {
            set += (stmt, &mut *nodes).into();
        }
        set
    }
}

#[derive(Debug, Copy, Clone)]
/// An `AttrStmt`, i.e. a statement that applies to either the whole graph, all
/// edges, or all nodes. Note that, in a canonical graph, `AttrStmt`s contain a
/// single statement.
pub enum AttrStmt<A> {
    /// An `AttrStmt` that applies to the whole graph.
    Graph(A),
    /// An `AttrStmt` that applies to all nodes of the graph.
    Node(A),
    /// An `AttrStmt` that applies to all edges of the graph.
    Edge(A),
}

impl<A> AttrStmt<A> {
    fn filter_map<F, B>(self, f: F) -> Option<AttrStmt<B>>
    where
        F: Fn(A) -> Option<B>,
    {
        match self {
            AttrStmt::Graph(a) => {
                if let Some(b) = f(a) {
                    Some(AttrStmt::Graph(b))
                } else {
                    None
                }
            }
            AttrStmt::Node(a) => {
                if let Some(b) = f(a) {
                    Some(AttrStmt::Node(b))
                } else {
                    None
                }
            }
            AttrStmt::Edge(a) => {
                if let Some(b) = f(a) {
                    Some(AttrStmt::Edge(b))
                } else {
                    None
                }
            }
        }
    }
}

impl<'a, A> Into<Vec<AttrStmt<A>>> for AstAttrStmt<'a, A> {
    fn into(self) -> Vec<AttrStmt<A>> {
        match self {
            AstAttrStmt::Graph(list) => {
                let alist: AList<A> = list.into();
                alist
                    .into_iter()
                    .map(|attr| AttrStmt::Graph(attr.into()))
                    .collect()
            }
            AstAttrStmt::Node(list) => {
                let alist: AList<A> = list.into();
                alist
                    .into_iter()
                    .map(|attr| AttrStmt::Node(attr.into()))
                    .collect()
            }
            AstAttrStmt::Edge(list) => {
                let alist: AList<A> = list.into();
                alist
                    .into_iter()
                    .map(|attr| AttrStmt::Edge(attr.into()))
                    .collect()
            }
        }
    }
}

#[cfg(feature = "display")]
impl<A> Display for AttrStmt<A>
where
    A: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            AttrStmt::Graph(attr) => write!(f, "graph {}", attr),
            AttrStmt::Edge(attr) => write!(f, "edge {}", attr),
            AttrStmt::Node(attr) => write!(f, "node {}", attr),
        }
    }
}
