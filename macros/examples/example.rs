use dot_parser::canonical::Graph as CanonicalGraph;
use dot_parser_macros::*;

fn main() {
    let graph =
        CanonicalGraph::from(from_dot_string!("digraph { A -> {B C}}"));
    println!("{:#?}", graph);
}
