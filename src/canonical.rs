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
    pub strict: bool,
    pub is_digraph: bool,
    pub name: Option<&'a str>,
    pub attr: Vec<AttrStmt<A>>,
    pub nodes: NodeSet<'a, A>,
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

#[derive(Debug)]
pub struct CannonicalNode<'a, A> {
    pub id: &'a str,
    pub port: Option<Port<'a>>,
    pub attr: AList<'a, A>,
}

impl<'a, A> From<NodeStmt<'a, A>> for CannonicalNode<'a, A> {
    fn from(stmt: NodeStmt<'a, A>) -> Self {
        CannonicalNode {
            id: stmt.node.id,
            port: stmt.node.port,
            attr: stmt.attr.map(|list| list.into())
                .unwrap_or(AList::empty())
        }
    }
}

impl<'a, A> From<&NodeID<'a>> for CannonicalNode<'a, A> {
    fn from(node: &NodeID<'a>) -> Self {
        CannonicalNode {
            id: node.id,
            port: node.port,
            attr: AList::empty(),
        }
    }
}

#[derive(Debug)]
pub struct NodeSet<'a, A> {
    set: HashMap<&'a str, CannonicalNode<'a, A>>,
}

impl<'a, A> NodeSet<'a, A> {
    fn insert_if_absent<'b>(&'b mut self, id: &'a str, or: CannonicalNode<'a, A>)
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

#[derive(Debug)]
pub struct EdgeSet<'a, A> {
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

#[derive(Debug)]
pub struct Edge<'a, A> {
    pub from: &'a str,
    pub to: &'a str,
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
pub enum AttrStmt<A> {
    Graph(A),
    Node(A),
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
