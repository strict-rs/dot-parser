use dot_parser_macros::*;
use petgraph::graph::Graph as PetGraph;
use dot_parser::canonical::Graph as CanonicalGraph;

fn main() {
    let petgraph: PetGraph<_, _> =
        CanonicalGraph::from(from_dot!("/tmp/graph.dot")).into();
    println!("{:#?}", petgraph);
}
