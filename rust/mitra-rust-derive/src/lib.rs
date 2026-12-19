//! `#[derive(Observe)]`: a value written as Mitra writes it, for the
//! rows `mitra::check_eq!` prints. A struct with named fields is
//! `Name { a: 1, b: true }`; a unit struct, `Name`; an enum's variant,
//! `E::V`, `E::V(1, 2)` with its values, or `E::V { a: 1, b: 2 }` with
//! its named fields, the variant named by its enum (a row reads one
//! variant when two enums have one of that name); a tuple struct, `Id(5)`, as a record that holds its values in
//! order.

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, parse_quote, Data, DeriveInput, Fields};

#[proc_macro_derive(Observe)]
pub fn derive_observe(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match observe(input) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

fn observe(mut input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let name = &input.ident;
    let shown = name.to_string();
    let body = match &input.data {
        Data::Struct(s) => match &s.fields {
            Fields::Named(fields) => {
                let names: Vec<_> = fields.named.iter().map(|f| f.ident.clone().unwrap()).collect();
                let labels: Vec<String> = names.iter().map(|n| n.to_string()).collect();
                quote! {
                    let fields: ::std::vec::Vec<::std::string::String> = ::std::vec![
                        #(::std::format!("{}: {}", #labels, ::mitra::Observe::observe(&self.#names))),*
                    ];
                    ::std::format!("{} {{ {} }}", #shown, fields.join(", "))
                }
            }
            Fields::Unit => quote! { ::std::string::String::from(#shown) },
            Fields::Unnamed(f) => {
                let places: Vec<_> = (0..f.unnamed.len()).map(syn::Index::from).collect();
                quote! {
                    let holds: ::std::vec::Vec<::std::string::String> = ::std::vec![
                        #(::mitra::Observe::observe(&self.#places)),*
                    ];
                    ::std::format!("{}({})", #shown, holds.join(", "))
                }
            }
        },
        Data::Enum(e) => {
            let mut arms = Vec::new();
            for v in &e.variants {
                let ident = &v.ident;
                // `Script::Halted`: named by its enum, so that a row reads
                // one variant when two enums have one of that name (gap 19).
                let label = format!("{shown}::{ident}");
                arms.push(match &v.fields {
                    Fields::Unit => quote! { Self::#ident => ::std::string::String::from(#label) },
                    Fields::Unnamed(f) => {
                        let holds: Vec<_> = (0..f.unnamed.len()).map(|i| format_ident!("v{i}")).collect();
                        quote! {
                            Self::#ident(#(#holds),*) => {
                                let holds: ::std::vec::Vec<::std::string::String> = ::std::vec![
                                    #(::mitra::Observe::observe(#holds)),*
                                ];
                                ::std::format!("{}({})", #label, holds.join(", "))
                            }
                        }
                    }
                    Fields::Named(f) => {
                        let names: Vec<_> = f.named.iter().map(|f| f.ident.clone().unwrap()).collect();
                        let labels: Vec<String> = names.iter().map(|n| n.to_string()).collect();
                        quote! {
                            Self::#ident { #(#names),* } => {
                                let fields: ::std::vec::Vec<::std::string::String> = ::std::vec![
                                    #(::std::format!("{}: {}", #labels, ::mitra::Observe::observe(#names))),*
                                ];
                                ::std::format!("{} {{ {} }}", #label, fields.join(", "))
                            }
                        }
                    }
                });
            }
            quote! { match self { #(#arms),* } }
        }
        Data::Union(_) => {
            return Err(syn::Error::new_spanned(
                &input.ident,
                "Observe: a union has no Mitra form",
            ))
        }
    };
    let params: Vec<_> = input
        .generics
        .type_params()
        .map(|p| p.ident.clone())
        .collect();
    let clause = input.generics.make_where_clause();
    for p in params {
        clause.predicates.push(parse_quote!(#p: ::mitra::Observe));
    }
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics ::mitra::Observe for #name #type_generics #where_clause {
            fn observe(&self) -> ::std::string::String {
                #body
            }
        }
    })
}
