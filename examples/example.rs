use pest::Parser;
use pest::iterators::Pairs;
use pest::error::Error;
use dot_parser::*;

#[derive(Debug)]
enum Attr<'a> {
    Label(&'a str)
}

fn parse_attr<'a>(attr: (&'a str, &'a str)) -> Option<Attr<'a>> {
    let (key, value) = attr;
    if let key = "label" {
        Some(Attr::Label(value))
    } else {
        None
    }
}

fn main() {
    let a_list = Graph::read_dot("digraph G{ 0 -> 1 [\"label\"=\"D!Label\"] 1 -> 0 [\"label\"=\"D?Info\"]}").unwrap();
    println!("{:#?}", a_list);

    println!("{:#?}", a_list.filter_map(&parse_attr));

    println!("{:#?}", canonical::Graph::from(a_list));
}
