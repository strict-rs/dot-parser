//! This modules implement "Canonical graphs". This is motivated by the fact
//! that graphs parsed naively may be difficult to work with, from a programming
//! viewpoint: typically, "attr_list" in the grammar are defined as 
//! "[ID = ID, ...][ID = ID, ...]". Therefore, we may want to flatten such
//! structures. This is done in the `canonical` module.
//!
//! The main structure of the module is `Graph`, which implements such a flatten
//! graph.

use std::collections::HashMap;
use std::ops::AddAssign;

use crate::ast::{
    Graph as AstGraph,
    AList,
    EdgeStmt,
    AttrStmt as AstAttrStmt,
    NodeStmt,
    NodeID,
    Port,
    Stmt,
};

/// A `Graph` is a structure that can be created from a regular
/// `Graph`, but that is more friendly to work with. For instance, in a `Graph`,
/// attributes are most often given as a list of list of `Attr`, while in a
/// `Graph`, the lists are flatten.
#[derive(Debug)]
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

impl <'a, A> From<AstGraph<'a, A>> for Graph<'a, A> 
where
    A: Clone
{
    fn from(graph: AstGraph<'a, A>) -> Self {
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
            .map(|stmt: AstAttrStmt<_>|{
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

/// A single node of the graph.
#[derive(Debug)]
pub struct Node<'a, A> {
    /// The identifier of the node.
    pub id: &'a str,
    /// The port of the node.
    pub port: Option<Port<'a>>,
    /// The attributes that apply to this node.
    pub attr: AList<'a, A>,
}

impl<'a, A> From<NodeStmt<'a, A>> for Node<'a, A> {
    fn from(stmt: NodeStmt<'a, A>) -> Self {
        Node {
            id: stmt.node.id,
            port: stmt.node.port,
            attr: stmt.attr.map(|list| list.into())
                .unwrap_or(AList::empty())
        }
    }
}

impl<'a, A> From<&NodeID<'a>> for Node<'a, A> {
    fn from(node: &NodeID<'a>) -> Self {
        Node {
            id: node.id,
            port: node.port,
            attr: AList::empty(),
        }
    }
}

/// A set of `Node`s.
#[derive(Debug)]
pub struct NodeSet<'a, A> {
    set: HashMap<&'a str, Node<'a, A>>,
}

impl<'a, A> NodeSet<'a, A> {
    fn insert_if_absent<'b>(&'b mut self, id: &'a str, or: Node<'a, A>)
    {
        // TODO: clarify what happens if id != or.id
        if let None = self.set.get(id) {
            self.set.insert(id, or);
        }
    }
}

impl<'a, A, I> From<I> for NodeSet<'a, A> 
where
    I: IntoIterator<Item=NodeStmt<'a, A>>
{
    fn from(nodes: I) -> Self {
        let set: HashMap<_, _> = nodes.into_iter()
            .map(|node| (node.node.id, node.into()))
            .collect();
        NodeSet { set }
    }
}

/// A set of `Edge`s.
#[derive(Debug)]
pub struct EdgeSet<'a, A> {
    /// `Edge`s of the set.
    pub set: Vec<Edge<'a, A>>,
}

impl<'a, A> EdgeSet<'a, A> {
    fn empty() -> Self {
        Self {
            set: Vec::new()
        }
    }
}

impl<'a, A> AddAssign for EdgeSet<'a, A> {
    fn add_assign(&mut self, mut rhs: Self) {
        self.set.append(&mut rhs.set)
    }
}

/// A single edge of the graph.
#[derive(Debug)]
pub struct Edge<'a, A> {
    /// The name of the origin of the edge.
    pub from: &'a str,
    /// The name of the destination of the edge.
    pub to: &'a str,
    /// A list of attributes that apply to this specific edge.
    pub attr: AList<'a, A>,
}

impl<'a, A> From<(EdgeStmt<'a, A>, &mut NodeSet<'a, A>)> for EdgeSet<'a, A> 
where
    A: Clone,
{
    fn from(tuple: (EdgeStmt<'a, A>, &mut NodeSet<'a, A>)) -> Self {
        let (stmt, nodes) = tuple;
        let mut from = stmt.node;
        let mut rhs = stmt.next;
        let mut set = Vec::new();
        let attr = stmt.attr.map(|list| list.into()).unwrap_or(AList::empty());

        loop {
            let to = rhs.node;
            let from_id = from.id;
            let to_id = to.id;

            nodes.insert_if_absent(from.id, (&from).into());
            nodes.insert_if_absent(to.id, (&to).into());

            let edge = Edge {
                from: from_id,
                to: to_id,
                attr: attr.clone(),
            };

            set.push(edge);

            if let None = rhs.next {
                    return EdgeSet { set, }
            }
            from = to;
            rhs = *(rhs.next.unwrap());
        }
    }
}

impl<'a, A, I> From<(I, &mut NodeSet<'a, A>)> for EdgeSet<'a, A> 
where
    I: IntoIterator<Item=EdgeStmt<'a, A>>,
    A: Clone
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

#[derive(Debug)]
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

impl<'a, A> Into<Vec<AttrStmt<A>>> for AstAttrStmt<'a, A> {
    fn into(self) -> Vec<AttrStmt<A>> {
        match self {
            AstAttrStmt::Graph(list) => {
                let alist: AList<'a, A> = list.into();
                alist.into_iter()
                    .map(|attr| AttrStmt::Graph(attr.into()))
                    .collect()
            },
            AstAttrStmt::Node(list) => {
                let alist: AList<'a, A> = list.into();
                alist.into_iter()
                    .map(|attr| AttrStmt::Node(attr.into()))
                    .collect()
            },
            AstAttrStmt::Edge(list) => {
                let alist: AList<'a, A> = list.into();
                alist.into_iter()
                    .map(|attr| AttrStmt::Edge(attr.into()))
                    .collect()
            },
        }
    }
}
