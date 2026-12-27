mod analysis;

use analysis::StringPolicy;
use inflector::cases::pascalcase::to_pascal_case;
use proc_macro2::{Ident, TokenStream};
use quote::quote;
use quote::{format_ident, ToTokens};
use regex::Regex;
use std::collections::BTreeMap;
use std::error::Error;
use syn::{FnArg, ForeignItem, ForeignItemFn, Item, ReturnType};

type CGResult<T> = Result<T, Box<dyn Error>>;

const LIB_PREFIX: &str = "lv_";

#[derive(Debug, Copy, Clone)]
enum WrapperError {
    Skip,
}

type WrapperResult<T> = Result<T, WrapperError>;

trait Rusty {
    type Parent;

    fn code(&self, parent: &Self::Parent) -> WrapperResult<TokenStream>;
}

#[derive(Clone)]
struct LvWidget {
    name: String,
    methods: Vec<LvFunc>,
}

impl LvWidget {
    pub fn is_base_object(&self) -> bool {
        self.name == "obj"
    }

    fn pascal_name(&self) -> String {
        to_pascal_case(&self.name)
    }
}

#[cfg(test)]
impl Rusty for LvWidget {
    type Parent = ();

    fn code(&self, _parent: &Self::Parent) -> WrapperResult<TokenStream> {
        let mut omissions = Vec::new();
        let result = self.generate(&mut omissions, &mut Vec::new());
        for omission in omissions {
            eprintln!("unsupported LVGL signature: {omission}");
        }
        result
    }
}

impl LvWidget {
    fn generate(
        &self,
        omissions: &mut Vec<String>,
        inventory: &mut Vec<String>,
    ) -> WrapperResult<TokenStream> {
        if self.is_base_object() {
            return Err(WrapperError::Skip);
        }
        let widget_name = format_ident!("{}", self.pascal_name());
        let mut methods = Vec::new();
        for method in &self.methods {
            let native = method.signature();
            if CodeGen::is_manually_implemented_method(&self.name, method) {
                inventory.push(format!("{native} | handwritten"));
                continue;
            }
            match method.code(self) {
                Ok(tokens) => {
                    // Inspect emitted signatures, including the actual unsafe
                    // qualifier and static borrows, independently of C types.
                    let file =
                        syn::parse2::<syn::File>(tokens.clone()).expect("valid generated items");
                    let mut signatures = Vec::new();
                    for item in file.items {
                        if let Item::Fn(f) = item {
                            if matches!(f.vis, syn::Visibility::Public(_)) {
                                signatures.push(f.sig.to_token_stream().to_string());
                            }
                        }
                    }
                    inventory.push(format!(
                        "{native} | {} {}",
                        self.name,
                        signatures.join(", ")
                    ));
                    methods.push(tokens)
                }
                Err(WrapperError::Skip) => {
                    let reason = if method.variadic {
                        "variadic"
                    } else {
                        "unsupported type"
                    };
                    inventory.push(format!("{native} | sys-only ({reason})"));
                    omissions.push(format!("{}: {}", method.name, reason));
                }
            }
        }
        Ok(quote! {
            define_object!(#widget_name);

            impl<'a> #widget_name<'a> {
                #(#methods)*
            }
        })
    }
}

#[derive(Clone)]
struct LvFunc {
    name: String,
    args: Vec<LvArg>,
    ret: Option<LvType>,
    variadic: bool,
}

impl LvFunc {
    pub fn new(name: String, args: Vec<LvArg>, ret: Option<LvType>) -> Self {
        Self {
            name,
            args,
            ret,
            variadic: false,
        }
    }

    pub fn is_method(&self) -> bool {
        if !self.args.is_empty() {
            let first_arg = &self.args[0];
            return first_arg.typ.is_object_pointer();
        }
        false
    }

    fn signature(&self) -> String {
        let mut args: Vec<_> = self
            .args
            .iter()
            .map(|a| a.typ.0.to_token_stream().to_string())
            .collect();
        if self.variadic {
            args.push("...".to_owned());
        }
        let result = self
            .ret
            .as_ref()
            .map(|ty| ty.0.to_token_stream().to_string())
            .unwrap_or_else(|| "()".to_owned());
        format!("{}({}) -> {result}", self.name, args.join(", "))
    }

    fn method_name(&self, parent: &LvWidget) -> String {
        let templ = format!("{}{}_", LIB_PREFIX, parent.name.as_str());
        self.name
            .strip_prefix(&templ)
            .unwrap_or(&self.name)
            .to_owned()
    }
}

impl Rusty for LvFunc {
    type Parent = LvWidget;

    fn code(&self, parent: &Self::Parent) -> WrapperResult<TokenStream> {
        if self.variadic || !self.is_method() {
            return Err(WrapperError::Skip);
        }
        let new_name = self.method_name(parent);
        let func_name = format_ident!("{}", new_name);
        let original_func_name = format_ident!("{}", self.name.as_str());

        // generate constructor
        if new_name.as_str().eq("create") {
            if self.args.len() != 1
                || !self
                    .ret
                    .as_ref()
                    .is_some_and(|ty| ty.is_object_pointer() && !ty.is_const())
            {
                return Err(WrapperError::Skip);
            }
            return Ok(quote! {

                pub fn create(parent: &'a impl crate::NativeObject) -> crate::LvResult<Self> {
                    Self::create_child(parent.raw())
                }

                fn create_child(parent: core::ptr::NonNull<rs_lvgl_sys::lv_obj_t>) -> crate::LvResult<Self> {
                    unsafe {
                        let ptr = rs_lvgl_sys::#original_func_name(
                            parent.as_ptr(),
                        );
                        if let Some(raw) = core::ptr::NonNull::new(ptr) {
                            let core = <crate::Obj as crate::Widget>::from_raw(raw).unwrap();
                            Ok(Self { core })
                        } else {
                            Err(crate::LvError::InvalidReference)
                        }
                    }
                }

                pub fn new() -> crate::LvResult<Self> {
                    Self::create_child(crate::display::get_scr_act()?.raw())
                }

            });
        }

        // Handle return values
        let return_type = match self.ret {
            // function returns void
            None => quote!(()),
            // function returns something
            _ => self.ret.as_ref().unwrap().return_code()?,
        };

        let receiver = if self.args[0].typ.is_const() {
            quote!(&self)
        } else {
            quote!(&mut self)
        };
        let params = &self.args[1..];
        let declarations = params
            .iter()
            .map(|arg| arg.code(self))
            .collect::<WrapperResult<Vec<_>>>()?;
        let values = params.iter().map(LvArg::get_value_usage);
        let optional_semicolon = self.ret.is_none().then(|| quote!(;));

        // Raw pointer arguments are not validated by this wrapper. Unlike a
        // pointer returned to the caller, an input/output pointer can be
        // dereferenced or retained by C as soon as the method is called.
        let requires_unsafe = self.args.iter().skip(1).any(|arg| {
            arg.typ.is_callback()
                || (arg.typ.is_pointer()
                    && (!arg.typ.is_str() || StringPolicy::of(&self.name) == StringPolicy::Unsafe))
        }) || matches!(
            self.name.as_str(),
            "lv_msgbox_close" | "lv_msgbox_close_async" | "lv_msgbox_add_close_button"
        );
        let (unsafety, safety_docs) = if requires_unsafe {
            let contract = format!(
                concat!(
                    "The caller must uphold the native contracts of `{}`: pointers must be ",
                    "valid and correctly aligned for every access, output memory must be writable, ",
                    "and buffers must cover the lengths passed to C. Null is allowed only where ",
                    "that LVGL API permits it. Any data retained by LVGL must remain valid until ",
                    "LVGL stops using it. Callbacks must remain callable on the UI thread and never unwind. Invalidate every alias before synchronous or deferred deletion, including descendants and pending callbacks.",
                ),
                self.name,
            );
            (
                quote!(unsafe),
                quote!(#[doc = "# Safety"] #[doc = #contract]),
            )
        } else {
            (quote!(), quote!())
        };

        Ok(quote! {
            #safety_docs
            pub #unsafety fn #func_name(#receiver #(, #declarations)*) -> #return_type {
                unsafe {
                    rs_lvgl_sys::#original_func_name(self.core.raw().as_ptr() #(, #values)*)#optional_semicolon
                }

            }
        })
    }
}

impl From<ForeignItemFn> for LvFunc {
    fn from(ffi: ForeignItemFn) -> Self {
        let ret = match ffi.sig.output {
            ReturnType::Default => None,
            ReturnType::Type(_, typ) => Some(typ.into()),
        };
        let mut function = Self::new(
            ffi.sig.ident.to_string(),
            ffi.sig
                .inputs
                .iter()
                .filter_map(|fa| {
                    // Since we know those are foreign functions, we only care about typed arguments
                    if let FnArg::Typed(tya) = fa {
                        Some(tya)
                    } else {
                        None
                    }
                })
                .map(|a| a.clone().into())
                .collect::<Vec<LvArg>>(),
            ret,
        );
        function.variadic = ffi.sig.variadic.is_some();
        function
    }
}

#[derive(Clone)]
struct LvArg {
    name: String,
    typ: LvType,
}

impl From<syn::PatType> for LvArg {
    fn from(fa: syn::PatType) -> Self {
        Self::new(fa.pat.to_token_stream().to_string(), fa.ty.into())
    }
}

impl LvArg {
    pub fn new(name: String, typ: LvType) -> Self {
        Self { name, typ }
    }

    pub fn get_name_ident(&self) -> Ident {
        // Filter Rust language keywords
        syn::parse_str::<syn::Ident>(self.name.as_str())
            .unwrap_or_else(|_| format_ident!("r#{}", self.name.as_str()))
    }

    pub fn get_value_usage(&self) -> TokenStream {
        let ident = self.get_name_ident();
        if self.typ.is_str() {
            quote! {
                #ident.as_ptr()
            }
        } else {
            quote! {
                #ident
            }
        }
    }
}

impl Rusty for LvArg {
    type Parent = LvFunc;

    fn code(&self, parent: &Self::Parent) -> WrapperResult<TokenStream> {
        let name = self.get_name_ident();
        let typ = if self.typ.is_str() && StringPolicy::of(&parent.name) == StringPolicy::Static {
            quote!(&'static cstr_core::CStr)
        } else {
            self.typ.code(self)?
        };
        Ok(quote! {
            #name: #typ
        })
    }
}

#[derive(Clone)]
struct LvType(Box<syn::Type>);

impl LvType {
    #[cfg(test)]
    fn new(name: String) -> Self {
        Self(Box::new(syn::parse_str(&name).expect("valid Rust type")))
    }

    pub fn from(ty: Box<syn::Type>) -> Self {
        Self(ty)
    }

    fn pointer(&self) -> Option<&syn::TypePtr> {
        match self.0.as_ref() {
            syn::Type::Ptr(ptr) => Some(ptr),
            _ => None,
        }
    }

    fn is_pointer(&self) -> bool {
        self.pointer().is_some()
    }

    fn is_callback(&self) -> bool {
        matches!(&*self.0, syn::Type::Path(path)
            if path.path.get_ident().is_some_and(|name| name.to_string().ends_with("_cb_t")))
    }

    fn is_object_pointer(&self) -> bool {
        self.pointer()
            .is_some_and(|p| matches!(&*p.elem, syn::Type::Path(t) if t.path.is_ident("lv_obj_t")))
    }

    pub fn is_const(&self) -> bool {
        self.pointer()
            .is_some_and(|p| matches!(p.mutability, syn::PointerMutability::Const(_)))
    }

    pub fn is_str(&self) -> bool {
        self.is_const() && self.pointer().is_some_and(|p| analysis::is_char(&p.elem))
    }

    fn return_code(&self) -> WrapperResult<TokenStream> {
        let ptr = self.pointer();
        let ty = ptr.map_or(&*self.0, |p| &*p.elem);
        let base = if ptr.is_some() && analysis::is_char(ty) {
            quote!(cty::c_char)
        } else {
            let syn::Type::Path(path) = ty else {
                return Err(WrapperError::Skip);
            };
            let ident = path.path.get_ident().ok_or(WrapperError::Skip)?;
            match ident.to_string().as_str() {
                "u16" | "u32" | "i32" | "i16" | "i8" | "u8" | "bool" => quote!(#ident),
                "size_t" => quote!(usize),
                name if name.starts_with("lv_") => quote!(rs_lvgl_sys::#ident),
                _ => return Err(WrapperError::Skip),
            }
        };
        Ok(match ptr {
            Some(_) if self.is_const() => quote!(*const #base),
            Some(_) => quote!(*mut #base),
            None => base,
        })
    }
}

impl Rusty for LvType {
    type Parent = LvArg;

    fn code(&self, _: &Self::Parent) -> WrapperResult<TokenStream> {
        if self.is_str() {
            Ok(quote!(&cstr_core::CStr))
        } else {
            self.return_code()
        }
    }
}

impl From<Box<syn::Type>> for LvType {
    fn from(t: Box<syn::Type>) -> Self {
        Self::from(t)
    }
}

/// Output for one effective target configuration.
#[non_exhaustive]
pub struct Generation {
    pub tokens: TokenStream,
    pub omissions: Vec<String>,
    /// Sorted native widget signatures with the generated Rust signatures,
    /// handwritten policy or reason for omission.
    pub inventory: Vec<String>,
}

/// Generator for the linked target's bindgen module.
pub struct CodeGen {
    widgets: Vec<LvWidget>,
}

impl CodeGen {
    pub fn from(code: &str) -> CGResult<Self> {
        let functions = Self::load_func_defs(code)?;
        let widgets = Self::extract_widgets(&functions)?;
        Ok(Self { widgets })
    }

    /// Generate target widgets and a deterministic omission report in one pass.
    pub fn generate(&self) -> Generation {
        let mut inventory = Vec::new();
        let mut omissions = Vec::new();
        let mut code = TokenStream::new();
        for widget in self.widgets.iter().filter(|w| !w.is_base_object()) {
            code.extend(
                widget
                    .generate(&mut omissions, &mut inventory)
                    .expect("non-base widget"),
            );
        }
        omissions.sort();
        inventory.sort();
        Generation {
            tokens: code,
            omissions,
            inventory,
        }
    }

    fn extract_widgets(functions: &[LvFunc]) -> CGResult<Vec<LvWidget>> {
        let widget_names = Self::get_widget_names(functions);

        let widgets = functions.iter().fold(BTreeMap::new(), |mut ws, f| {
            for widget_name in &widget_names {
                if f.name
                    .starts_with(format!("{}{}_", LIB_PREFIX, widget_name).as_str())
                    && f.is_method()
                {
                    ws.entry(widget_name.clone())
                        .or_insert_with(|| LvWidget {
                            name: widget_name.clone(),
                            methods: Vec::new(),
                        })
                        .methods
                        .push(f.clone())
                }
            }
            ws
        });

        Ok(widgets.values().cloned().collect())
    }

    fn is_manually_implemented_method(widget: &str, func: &LvFunc) -> bool {
        let Some((_, method)) = func
            .name
            .strip_prefix(LIB_PREFIX)
            .and_then(|s| s.split_once('_'))
        else {
            return false;
        };
        analysis::handwritten(widget, method)
    }

    fn get_widget_names(functions: &[LvFunc]) -> Vec<String> {
        let reg = format!("^{}([^_]+)_create$", LIB_PREFIX);
        let create_func = Regex::new(reg.as_str()).unwrap();

        functions
            .iter()
            .filter(|e| create_func.is_match(e.name.as_str()) && e.args.len() == 1)
            .map(|f| {
                String::from(
                    create_func
                        .captures(f.name.as_str())
                        .unwrap()
                        .get(1)
                        .unwrap()
                        .as_str(),
                )
            })
            .collect::<Vec<_>>()
    }

    fn load_func_defs(bindgen_code: &str) -> CGResult<Vec<LvFunc>> {
        let ast: syn::File = syn::parse_str(bindgen_code)?;
        let fns = ast
            .items
            .into_iter()
            .filter_map(|e| {
                if let Item::ForeignMod(fm) = e {
                    Some(fm)
                } else {
                    None
                }
            })
            .flat_map(|e| {
                e.items.into_iter().filter_map(|it| {
                    if let ForeignItem::Fn(f) = it {
                        Some(f)
                    } else {
                        None
                    }
                })
            })
            .filter(|ff| ff.sig.ident.to_string().starts_with(LIB_PREFIX))
            .map(|ff| ff.into())
            .collect::<Vec<LvFunc>>();
        Ok(fns)
    }
}

#[cfg(test)]
mod test {
    use crate::{CodeGen, LvArg, LvFunc, LvType, LvWidget, Rusty};
    use quote::quote;

    #[test]
    fn retention_variadics_and_prefixes_are_explicit() {
        let cg = CodeGen::from(
            r#"extern "C" {
            fn lv_label_create(parent: *mut lv_obj_t) -> *mut lv_obj_t;
            fn lv_label_set_text_static(obj: *mut lv_obj_t, text: *const cty::c_char);
            fn lv_label_unreviewed(obj: *mut lv_obj_t, text: *const cty::c_char);
            fn lv_label_set_cb(obj: *mut lv_obj_t, cb: lv_anim_start_cb_t);
            fn lv_label_get_x(obj: *const lv_obj_t) -> i32;
            fn lv_label_printf(obj: *mut lv_obj_t, fmt: *const cty::c_char, ...);
            fn lv_label_extra(obj: *mut lv_obj_t, data: *mut *mut lv_point_t);
            fn lv_labelish_method(obj: *mut lv_obj_t);
        }"#,
        )
        .unwrap();
        let crate::Generation {
            tokens,
            omissions,
            inventory,
        } = cg.generate();
        assert_eq!(inventory.len(), 7);
        assert!(inventory
            .iter()
            .any(|r| r.contains("label unsafe fn set_cb")));
        assert!(inventory.iter().any(|r| r.ends_with("sys-only (variadic)")));
        assert_eq!(inventory, cg.generate().inventory);
        let code = tokens.to_string();
        assert!(code.contains("unsafe fn set_cb"));
        assert!(code.contains("fn get_x (& self)"));
        assert!(code.contains("& 'static cstr_core"));
        assert!(code.contains("unsafe fn unreviewed"));
        assert!(!code.contains("labelish"));
        assert_eq!(
            omissions,
            [
                "lv_label_extra: unsupported type",
                "lv_label_printf: variadic"
            ]
        );
    }

    #[test]
    fn can_load_bindgen_fns() {
        let bindgen_code = quote! {
            extern "C" {
                #[doc = " Return with the screen of an object"]
                #[doc = " @param obj pointer to an object"]
                #[doc = " @return pointer to a screen"]
                pub fn lv_obj_get_screen(obj: *const lv_obj_t) -> *mut lv_obj_t;
            }
        };

        let cg = CodeGen::load_func_defs(bindgen_code.to_string().as_str()).unwrap();

        let ffn = cg.first().unwrap();
        assert_eq!(ffn.name, "lv_obj_get_screen");
        assert_eq!(ffn.args[0].name, "obj");
    }

    #[test]
    fn can_identify_widgets_from_function_names() {
        let funcs = vec![
            LvFunc::new(
                "lv_obj_create".to_string(),
                vec![LvArg::new(
                    "parent".to_string(),
                    LvType::new("abc".to_string()),
                )],
                None,
            ),
            LvFunc::new(
                "lv_btn_create".to_string(),
                vec![LvArg::new(
                    "parent".to_string(),
                    LvType::new("abc".to_string()),
                )],
                None,
            ),
            LvFunc::new(
                "lv_do_something".to_string(),
                vec![LvArg::new(
                    "parent".to_string(),
                    LvType::new("abc".to_string()),
                )],
                None,
            ),
            LvFunc::new(
                "lv_invalid_create".to_string(),
                vec![
                    LvArg::new("parent".to_string(), LvType::new("abc".to_string())),
                    LvArg::new("copy_from".to_string(), LvType::new("bcf".to_string())),
                ],
                None,
            ),
            LvFunc::new(
                "lv_cb_create".to_string(),
                vec![LvArg::new(
                    "parent".to_string(),
                    LvType::new("abc".to_string()),
                )],
                None,
            ),
        ];

        let widget_names = CodeGen::get_widget_names(&funcs);

        assert_eq!(widget_names.len(), 3);
    }

    #[test]
    fn generate_method_wrapper() {
        // pub fn lv_arc_set_bg_end_angle(arc: *mut lv_obj_t, end: u16);
        let arc_set_bg_end_angle = LvFunc::new(
            "lv_arc_set_bg_end_angle".to_string(),
            vec![
                LvArg::new("arc".to_string(), LvType::new("*mut lv_obj_t".to_string())),
                LvArg::new("end".to_string(), LvType::new("u16".to_string())),
            ],
            None,
        );
        let arc_widget = LvWidget {
            name: "arc".to_string(),
            methods: vec![],
        };

        let code = arc_set_bg_end_angle.code(&arc_widget).unwrap();
        let expected_code = quote! {
            pub fn set_bg_end_angle(&mut self, end: u16) -> () {
                unsafe {
                    rs_lvgl_sys::lv_arc_set_bg_end_angle(self.core.raw().as_ptr(), end);
                }
            }
        };

        assert_eq!(code.to_string(), expected_code.to_string());
    }

    #[test]
    fn raw_pointer_arguments_require_unsafe_but_pointer_returns_do_not() {
        for (declaration, expected_unsafe) in [
            (
                quote!(
                    fn lv_label_get_letter_pos(label: *mut lv_obj_t, id: u32, pos: *mut lv_point_t);
                ),
                true,
            ),
            (
                quote!(
                    fn lv_label_set_points(
                        label: *mut lv_obj_t,
                        points: *const lv_point_t,
                        count: u32,
                    );
                ),
                true,
            ),
            (
                quote!(
                    fn lv_label_write_text(label: *mut lv_obj_t, text: *mut cty::c_char);
                ),
                true,
            ),
            (
                quote!(
                    fn lv_label_get_points(label: *const lv_obj_t) -> *const lv_point_t;
                ),
                false,
            ),
            (
                quote!(
                    fn lv_label_set_text(label: *mut lv_obj_t, text: *const cty::c_char);
                ),
                false,
            ),
        ] {
            let definitions =
                CodeGen::load_func_defs(&quote!(extern "C" { pub #declaration }).to_string())
                    .unwrap();
            let widget = LvWidget {
                name: "label".into(),
                methods: vec![],
            };
            let generated = definitions[0].code(&widget).unwrap();
            let method: syn::ImplItemFn = syn::parse2(generated.clone()).unwrap();
            assert_eq!(
                matches!(method.sig.safety, syn::Safety::Unsafe(_)),
                expected_unsafe,
                "{generated}"
            );
            assert_eq!(generated.to_string().contains("# Safety"), expected_unsafe);
        }
    }

    #[test]
    fn generate_method_wrapper_for_str_types_as_argument() {
        let bindgen_code = quote! {
            extern "C" {
                #[doc = " Set a new text for a label. Memory will be allocated to store the text by the label."]
                #[doc = " @param label pointer to a label object"]
                #[doc = " @param text '\\0' terminated character string. NULL to refresh with the current text."]
                pub fn lv_label_set_text(label: *mut lv_obj_t, text: *const cty::c_char);
            }
        };
        let cg = CodeGen::load_func_defs(bindgen_code.to_string().as_str()).unwrap();

        let label_set_text = cg.first().unwrap().clone();
        let parent_widget = LvWidget {
            name: "label".to_string(),
            methods: vec![],
        };

        let code = label_set_text.code(&parent_widget).unwrap();
        let expected_code = quote! {

            pub fn set_text(&mut self, text: &cstr_core::CStr) -> () {
                unsafe {
                    rs_lvgl_sys::lv_label_set_text(
                        self.core.raw().as_ptr(),
                        text.as_ptr()
                    );
                }
            }

        };

        assert_eq!(code.to_string(), expected_code.to_string());
    }

    #[test]
    fn generate_method_wrapper_for_void_return() {
        let bindgen_code = quote! {
            extern "C" {
                #[doc = " Set a new text for a label. Memory will be allocated to store the text by the label."]
                #[doc = " @param label pointer to a label object"]
                #[doc = " @param text '\\0' terminated character string. NULL to refresh with the current text."]
                pub fn lv_label_set_text(label: *mut lv_obj_t, text: *const cty::c_char);
            }
        };
        let cg = CodeGen::load_func_defs(bindgen_code.to_string().as_str()).unwrap();

        let label_set_text = cg.first().unwrap().clone();
        let parent_widget = LvWidget {
            name: "label".to_string(),
            methods: vec![],
        };

        let code = label_set_text.code(&parent_widget).unwrap();
        let expected_code = quote! {
            pub fn set_text(&mut self, text: &cstr_core::CStr) -> () {
                unsafe {
                    rs_lvgl_sys::lv_label_set_text(
                        self.core.raw().as_ptr(),
                        text.as_ptr()
                    );
                }
            }
        };

        assert_eq!(code.to_string(), expected_code.to_string());
    }

    #[test]
    fn generate_method_wrapper_for_boolean_return() {
        let bindgen_code = quote! {
            extern "C" {
                pub fn lv_label_get_recolor(label: *mut lv_obj_t) -> bool;
            }
        };
        let cg = CodeGen::load_func_defs(bindgen_code.to_string().as_str()).unwrap();

        let label_get_recolor = cg.first().unwrap().clone();
        let parent_widget = LvWidget {
            name: "label".to_string(),
            methods: vec![],
        };

        let code = label_get_recolor.code(&parent_widget).unwrap();
        let expected_code = quote! {
            pub fn get_recolor(&mut self) -> bool {
                unsafe {
                    rs_lvgl_sys::lv_label_get_recolor(
                        self.core.raw().as_ptr()
                    )
                }
            }
        };

        assert_eq!(code.to_string(), expected_code.to_string());
    }

    #[test]
    fn generate_method_wrapper_for_uint32_return() {
        let bindgen_code = quote! {
            extern "C" {
                pub fn lv_label_get_text_selection_start(label: *mut lv_obj_t) -> u32;
            }
        };
        let cg = CodeGen::load_func_defs(bindgen_code.to_string().as_str()).unwrap();

        let label_get_text_selection_start = cg.first().unwrap().clone();
        let parent_widget = LvWidget {
            name: "label".to_string(),
            methods: vec![],
        };

        let code = label_get_text_selection_start.code(&parent_widget).unwrap();
        let expected_code = quote! {
            pub fn get_text_selection_start(&mut self) -> u32 {
                unsafe {
                    rs_lvgl_sys::lv_label_get_text_selection_start(
                        self.core.raw().as_ptr()
                    )
                }
            }
        };

        assert_eq!(code.to_string(), expected_code.to_string());
    }

    #[test]
    fn generate_basic_widget_code() {
        let arc_widget = LvWidget {
            name: "arc".to_string(),
            methods: vec![],
        };

        let code = arc_widget.code(&()).unwrap();
        let expected_code = quote! {
            define_object!(Arc);

            impl<'a> Arc<'a> {

            }
        };

        assert_eq!(code.to_string(), expected_code.to_string());
    }

    #[test]
    fn generate_widget_with_constructor_code() {
        let arc_create = LvFunc::new(
            "lv_arc_create".to_string(),
            vec![LvArg::new(
                "par".to_string(),
                LvType::new("*mut lv_obj_t".to_string()),
            )],
            Some(LvType::new("*mut lv_obj_t".to_string())),
        );

        let arc_widget = LvWidget {
            name: "arc".to_string(),
            methods: vec![arc_create],
        };

        let code = arc_widget.code(&()).unwrap();
        let expected_code = quote! {
            define_object!(Arc);

            impl<'a> Arc<'a> {
                pub fn create(parent: &'a impl crate::NativeObject) -> crate::LvResult<Self> {
                    Self::create_child(parent.raw())
                }

                fn create_child(parent: core::ptr::NonNull<rs_lvgl_sys::lv_obj_t>) -> crate::LvResult<Self> {
                    unsafe {
                        let ptr = rs_lvgl_sys::lv_arc_create(
                            parent.as_ptr(),
                        );
                        if let Some(raw) = core::ptr::NonNull::new(ptr) {
                            let core = <crate::Obj as crate::Widget>::from_raw(raw).unwrap();
                            Ok(Self { core })
                        } else {
                            Err(crate::LvError::InvalidReference)
                        }
                    }
                }

                pub fn new() -> crate::LvResult<Self> {
                    Self::create_child(crate::display::get_scr_act()?.raw())
                }
            }
        };

        assert_eq!(code.to_string(), expected_code.to_string());
    }
}
