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
    println!("{}", ast::Graph::read_dot("digraph G{ 0 ->  [\"label\"=\"D!Label\"] 1 -> 0 [\"label\"=\"D?Info\"]}").err().unwrap());

    let raw = ast::Graph::read_dot("digraph G{ 0 -> 1 [\"label\"=\"D!Label\"] 1 -> 0 [\"label\"=\"D?Info\"]}").unwrap();
    println!("{:#?}", raw);

    let mapped = raw.filter_map(&parse_attr);
    println!("{:#?}", mapped);

    let canonical = canonical::Graph::from(mapped);
    println!("{:#?}", canonical);
}
