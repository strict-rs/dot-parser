use dot_parser::*;

#[derive(Debug, Clone, Copy)]
enum Attr<'a> {
    Label(&'a str)
}

fn parse_attr<'a>(attr: (&'a str, &'a str)) -> Option<Attr<'a>> {
    let (key, value) = attr;
    if key == "label" {
        Some(Attr::Label(value))
    } else {
        None
    }
}

fn main() {
    //println!("{}", ast::Graph::read_dot("digraph G{ 0 ->  [\"label\"=\"D!Label\"] 1 -> 0 [\"label\"=\"D?Info\"]}").err().unwrap());

    let raw = ast::Graph::try_from("graph {
node[style=filled]; a b c d;
a -> b
}");
    match raw {
        Ok(graph) => {
            //println!("{:#?}", graph);
            //println!("{:#?}", canonical::Graph::from(graph));
            let petgraph: petgraph::graph::Graph<_, _> = canonical::Graph::from(graph).into();
            println!("{:#?}", petgraph);
        },
        Err(e) => {
            println!("{}", e);
        }
    }
}
