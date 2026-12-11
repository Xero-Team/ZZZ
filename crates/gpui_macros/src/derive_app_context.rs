use proc_macro::TokenStream;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

use crate::get_simple_attribute_field;

pub fn derive_app_context(input: TokenStream) -> TokenStream {
    let ast = parse_macro_input!(input as DeriveInput);

    let app_variable = match get_simple_attribute_field(&ast, "app") {
        Ok(Some(app_variable)) => app_variable,
        Ok(None) => {
            return quote! {
                compile_error!("Derive must have an #[app] attribute to detect the &mut App field");
            }
            .into();
        }
        Err(error) => return error.to_compile_error().into(),
    };

    let type_name = &ast.ident;
    let (impl_generics, type_generics, where_clause) = ast.generics.split_for_impl();

    let r#gen = quote! {
        impl #impl_generics ::gpui::AppContext for #type_name #type_generics
        #where_clause
        {
            fn with_app<R>(&self, f: impl FnOnce(&::gpui::App) -> R) -> R {
                self.#app_variable.with_app(f)
            }

            fn with_app_mut<R>(&mut self, f: impl FnOnce(&mut ::gpui::App) -> R) -> R {
                self.#app_variable.with_app_mut(f)
            }

            fn as_mut<'y, 'z, T>(
                &'y mut self,
                handle: &'z ::gpui::Entity<T>,
            ) -> ::gpui::GpuiBorrow<'y, T>
            where
                T: 'static,
            {
                self.#app_variable.as_mut(handle)
            }

            fn background_spawn<R>(&self, future: impl std::future::Future<Output = R> + Send + 'static) -> ::gpui::Task<R>
            where
                R: Send + 'static,
            {
                self.#app_variable.background_spawn(future)
            }
        }
    };

    r#gen.into()
}
