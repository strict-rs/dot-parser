use std::convert::TryFrom;
extern crate proc_macro;
use quote::quote;
use litrs::StringLit;
use dot_parser::ast::Graph;

#[proc_macro]
pub fn from_dot(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input = proc_macro2::TokenStream::from(input);
    let tokens: Vec<_> = input.into_iter().collect();
    if tokens.len() != 1 {
        let output: proc_macro2::TokenStream = {
            quote! {
                    compile_error!("Expect a single path argument")
            }
        };
        println!("{:?}", output);
        return proc_macro::TokenStream::from(output)
    }
    let token = tokens.into_iter().next().unwrap();
    let str_lit = match StringLit::try_from(token) {
        Err(e) => return e.to_compile_error(),
        Ok(lit) => lit,
    };
    let graph = match Graph::from_file(str_lit.value()) {
        Err(f) => {
            let msg = format!("{}", f);
            return quote!{ compile_error!(#msg)}.into()
        },
        Ok(graph) => graph,
    };

    let output: proc_macro2::TokenStream = quote! { #graph };
    return proc_macro::TokenStream::from(output)
}
