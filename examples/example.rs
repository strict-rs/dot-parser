use dot_parser::*;

fn main() {
    let raw = ast::Graph::try_from(
        "digraph {
A -> B
}",
    );
    match raw {
        Ok(graph) => {
            //println!("{:#?}", graph);
            //println!("{:#?}", canonical::Graph::from(graph));
            let petgraph: petgraph::graph::Graph<_, _> = canonical::Graph::from(graph).into();
            println!("{:#?}", petgraph);
        }
        Err(e) => {
            println!("{}", e);
        }
    }
}
