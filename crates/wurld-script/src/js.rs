//! Running a script natively: an embedded JavaScript engine (Boa, pure Rust)
//! evaluates the `.js` file against `wurld.js` and hands back the graph.
//!
//! A script sees no files, network, clock or `Math.random`; `import` reaches
//! `"wurld"` and other scripts beside it, which the host reads. The maths
//! functions of `Math` are replaced by `libm`'s, so a number a script computes
//! is the same on every machine and in every engine.

use crate::{Compiled, ScriptError};
use boa_engine::builtins::promise::PromiseState;
use boa_engine::module::{Module, ModuleLoader, ModuleRequest, Referrer};
use boa_engine::object::ObjectInitializer;
use boa_engine::property::Attribute;
use boa_engine::{Context, JsError, JsResult, JsString, JsValue, NativeFunction, Source, js_string};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

/// Reads a script by its path under the root, with `/` between parts.
pub type Reader = Rc<dyn Fn(&str) -> Result<String, String>>;

const LIBRARY: &str = "wurld";

struct Loader {
    read: Reader,
    library: RefCell<Option<Module>>,
    modules: RefCell<BTreeMap<String, Module>>,
}

fn type_error(message: String) -> JsError {
    boa_engine::JsNativeError::typ().with_message(message).into()
}

/// `specifier` as seen from the script `from`: a path under the root, or an error.
fn resolve(from: &str, specifier: &str) -> Result<String, String> {
    if !specifier.starts_with("./") && !specifier.starts_with("../") {
        return Err(format!(
            "cannot import `{specifier}`: scripts import \"wurld\" and files beside them, like \"./parts.js\""
        ));
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in specifier.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("cannot import `{specifier}`: it is outside the library"));
                }
            }
            part => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

impl Loader {
    fn library(&self, context: &mut Context) -> JsResult<Module> {
        if let Some(module) = &*self.library.borrow() {
            return Ok(module.clone());
        }
        let source = crate::wurld_js();
        let module = Module::parse(
            Source::from_bytes(source.as_bytes()).with_path(Path::new(LIBRARY)),
            None,
            context,
        )?;
        *self.library.borrow_mut() = Some(module.clone());
        Ok(module)
    }

    fn script(&self, name: &str, source: &str, context: &mut Context) -> JsResult<Module> {
        let module = Module::parse(
            Source::from_bytes(source.as_bytes()).with_path(Path::new(name)),
            None,
            context,
        )
        .map_err(|e| {
            // A syntax error says `at line L, col C`; put the file in front.
            let text = e.to_string();
            let position = text.rsplit_once(" at line ").and_then(|(message, at)| {
                let (line, rest) = at.split_once(", col ")?;
                let column: String = rest.chars().take_while(char::is_ascii_digit).collect();
                Some(format!("{name}:{line}:{column}: {message}"))
            });
            type_error(position.unwrap_or(format!("{name}: {text}")))
        })?;
        self.modules.borrow_mut().insert(name.to_owned(), module.clone());
        Ok(module)
    }
}

impl ModuleLoader for Loader {
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let specifier = request.specifier().to_std_string_lossy();
        let context = &mut *context.borrow_mut();
        if specifier == LIBRARY {
            return self.library(context);
        }
        let from = referrer
            .path()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = resolve(&from, &specifier).map_err(type_error)?;
        if let Some(module) = self.modules.borrow().get(&name) {
            return Ok(module.clone());
        }
        let source = (self.read)(&name).map_err(|e| type_error(format!("cannot import `{specifier}`: {e}")))?;
        lint(self.library(context)?, &name, &source, context)?;
        self.script(&name, &source, context)
    }
}

fn call(library: &Module, function: &str, args: &[JsValue], context: &mut Context) -> JsResult<String> {
    let function = library
        .namespace(context)
        .get(JsString::from(function), context)?
        .as_callable()
        .ok_or_else(|| type_error(format!("wurld.js has no `{function}`")))?;
    let value = function.call(&JsValue::undefined(), args, context)?;
    Ok(value.to_string(context)?.to_std_string_lossy())
}

fn lint(library: Module, name: &str, source: &str, context: &mut Context) -> JsResult<()> {
    let found = call(&library, "__lint", &[JsString::from(source).into()], context)?;
    if found.is_empty() {
        return Ok(());
    }
    let at: serde_json::Value = serde_json::from_str(&found).unwrap_or_default();
    Err(type_error(format!(
        "{name}:{}:{}: {}",
        at["line"],
        at["column"],
        at["message"].as_str().unwrap_or_default()
    )))
}

macro_rules! maths {
    ($object:ident: $($name:ident)*; $($name2:ident)*) => {
        $($object.function(
            NativeFunction::from_fn_ptr(|_, args, context| {
                let x = args.first().cloned().unwrap_or_default().to_number(context)?;
                Ok(JsValue::from(libm::$name(x)))
            }),
            js_string!(stringify!($name)),
            1,
        );)*
        $($object.function(
            NativeFunction::from_fn_ptr(|_, args, context| {
                let x = args.first().cloned().unwrap_or_default().to_number(context)?;
                let y = args.get(1).cloned().unwrap_or_default().to_number(context)?;
                Ok(JsValue::from(libm::$name2(x, y)))
            }),
            js_string!(stringify!($name2)),
            2,
        );)*
    };
}

/// Locks the engine down and swaps in the deterministic maths.
fn prepare(context: &mut Context) -> JsResult<()> {
    let mut maths = ObjectInitializer::new(context);
    maths!(maths: sin cos tan asin acos atan sinh cosh tanh asinh acosh atanh exp expm1 log log2 log10 log1p cbrt; atan2 pow hypot);
    let maths = maths.build();
    context.register_global_property(js_string!("__wurld_math"), maths, Attribute::all())?;
    context.eval(Source::from_bytes(crate::HARDEN_JS.as_bytes()))?;
    let limits = context.runtime_limits_mut();
    limits.set_loop_iteration_limit(20_000_000);
    limits.set_recursion_limit(2_000);
    Ok(())
}

fn engine_error(error: &JsError, library: Option<&Module>, context: &mut Context) -> ScriptError {
    // Errors raised by the loader already carry `file:line:column: message`.
    let text = error.to_string();
    let plain = text.lines().next().unwrap_or_default();
    let plain = plain
        .strip_prefix("TypeError: ")
        .unwrap_or(plain)
        .trim_end_matches(" (native)")
        .replace(
            "RuntimeLimitError: reached the maximum number of iteration loops on this execution",
            "a loop ran more than 20 million times; scripts must finish",
        );
    if let Some(error) = ScriptError::parse(&plain) {
        return error;
    }
    let described = library.and_then(|library| {
        let value = error.clone().into_opaque(context).ok()?;
        let json = call(library, "__where", &[value], context).ok()?;
        serde_json::from_str::<ScriptError>(&json).ok()
    });
    described.unwrap_or(ScriptError {
        file: String::new(),
        line: 0,
        column: 0,
        message: plain,
    })
}

/// Evaluates the script `name` (a path under the root, with `/`) whose text is
/// `source`. `read` supplies the scripts it imports.
pub fn compile_source(name: &str, source: &str, read: Reader) -> Result<Compiled, ScriptError> {
    let loader = Rc::new(Loader {
        read,
        library: RefCell::default(),
        modules: RefCell::default(),
    });
    let mut context = Context::builder()
        .module_loader(loader.clone())
        .build()
        .map_err(|e| ScriptError::plain(e.to_string()))?;
    let context = &mut context;
    prepare(context).map_err(|e| engine_error(&e, None, context))?;
    let library = loader.library(context).map_err(|e| engine_error(&e, None, context))?;
    let ready = library.load_link_evaluate(context);
    context.run_jobs().map_err(|e| engine_error(&e, None, context))?;
    if let PromiseState::Rejected(error) = ready.state() {
        return Err(engine_error(&JsError::from_opaque(error), None, context));
    }
    lint(library.clone(), name, source, context).map_err(|e| engine_error(&e, None, context))?;
    let module = loader
        .script(name, source, context)
        .map_err(|e| engine_error(&e, None, context))?;
    let promise = module.load_link_evaluate(context);
    context
        .run_jobs()
        .map_err(|e| engine_error(&e, Some(&library), context))?;
    match promise.state() {
        PromiseState::Fulfilled(_) => {}
        PromiseState::Rejected(error) => {
            return Err(engine_error(&JsError::from_opaque(error), Some(&library), context));
        }
        PromiseState::Pending => {
            return Err(ScriptError::plain(
                "the script did not finish: top-level `await` never resolved",
            ));
        }
    }
    let exported = module.namespace(context);
    let json = call(&library, "__compile", &[exported.into()], context)
        .map_err(|e| engine_error(&e, Some(&library), context))?;
    let mut compiled = Compiled::from_json(&json).map_err(|mut e| {
        if e.file.is_empty() {
            e.file = name.to_owned();
        }
        e
    })?;
    compiled.files = std::iter::once(name.to_owned())
        .chain(loader.modules.borrow().keys().filter(|k| *k != name).cloned())
        .collect();
    Ok(compiled)
}
