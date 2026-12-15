//! The negotiation between the loader and a package's library, the way the
//! Vulkan loader negotiates with a layer. A package whose manifest names a
//! `library` and its `negotiate` symbol (src/packages.rs) is a cdylib that
//! exports that function:
//!
//! ```ignore
//! lab::negotiate!(o3de_lighting_negotiate, ["investigations" => investigations as InvestigationsFn]);
//! ```
//!
//! The loader opens the library, fills a `Negotiation` (its interface
//! version, its lab's build, and a map to fill) and calls the function. The
//! function checks them and registers the package's method handles in the map
//! by name, through the loader's `register`; the loader then asks the map for
//! a handle by name (`Handles`).
//!
//! The structure is C, and `negotiate!` expands in the library: everything
//! the function does before it registers a handle is compiled into the
//! library, against the lab it was built with (its `ABI`, a constant), and
//! touches only the structure. So a library built against another lab can
//! still read it and refuse, before it calls any of this lab's code. The
//! handles are Rust functions, valid only when the library links the very
//! lab the binary does, which that check ensures.
//!
//! The negotiation also hands the library its imports: the handles of the
//! libraries of the packages its manifest imports (`abi::RlPackage`), opened
//! before it. Through them it resolves the C functions it imports from them
//! (`abi::Import`, named in its `negotiate!`), before it answers; the C ABI
//! between packages is `abi`'s.
//!
//! Last, it hands the library the names of its manifest's `[[dependency]]`
//! packages that are unavailable (src/packages.rs), with a flag for each in
//! the loader's memory. The library flags each one it cannot do without (all
//! but those its `negotiate!` names `optional [..]`) and answers `WAIT` when
//! it flagged any, registering no handle; its package then waits.

pub mod abi;

use crate::investigation::Investigation;
use abi::{RlBuffer, RlPackage, RlStr};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_void};

/// The interface version this loader speaks; a library speaks the same one.
pub const INTERFACE_VERSION: u32 = 3;

/// The lab's build: its version, the compiler, and a hash of its sources
/// (build.rs). A library compiled against another build is refused.
pub const ABI: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "/",
    env!("LAB_RUSTC"),
    "/",
    env!("LAB_SOURCE_HASH")
);

/// What a negotiation function returns.
pub const NEGOTIATED: i32 = 0;
pub const ERROR_STRUCT: i32 = 1;
pub const ERROR_VERSION: i32 = 2;
pub const ERROR_ABI: i32 = 3;
pub const ERROR_HANDLE: i32 = 4;
/// An import could not be resolved; why is in `message`.
pub const ERROR_IMPORT: i32 = 5;
/// It cannot do without a missing dependency: it flagged each in `required`, and registered no handle.
pub const WAIT: i32 = 6;

/// The loader's side of the negotiation.
#[repr(C)]
pub struct Negotiation {
    /// `size_of::<Negotiation>()` as the loader knows it.
    pub struct_size: usize,
    /// In: the loader's version. Out: the library's (the same).
    pub interface_version: u32,
    /// The loader's lab build (`ABI`), UTF-8.
    pub abi: *const u8,
    pub abi_len: usize,
    /// The loader's handle map, passed back to `register`.
    pub map: *mut c_void,
    /// Registers one handle by name (a NUL-terminated string); returns
    /// `NEGOTIATED`, or `ERROR_HANDLE` for a name registered twice.
    pub register:
        unsafe extern "C" fn(map: *mut c_void, name: *const c_char, handle: *const c_void) -> i32,
    /// The libraries of the packages its manifest imports (those
    /// that have one), in the manifest's order.
    pub imports: *const RlPackage,
    pub imports_len: usize,
    /// The loader's buffer for why the library refused.
    pub message: RlBuffer,
    /// The `[[dependency]]` packages and optional imports that are unavailable, by name, in the manifest's order.
    pub missing: *const RlStr,
    pub missing_len: usize,
    /// The loader's flags, `missing_len` of them, all 0: the library sets 1 for each missing dependency it cannot
    /// do without.
    pub required: *mut u8,
}

/// A negotiation function, as the manifest's `negotiate` names it.
pub type NegotiateFn = unsafe extern "C" fn(negotiation: *mut Negotiation) -> i32;

/// The handle `investigations`: the package's investigations, as the homepage lists them.
pub type InvestigationsFn = fn() -> &'static [&'static dyn Investigation];

/// The optional handle `features`: the viewer features the package adds (src/feature/), each a tab of the
/// dock for the investigations it is available to.
pub type FeaturesFn = fn() -> &'static [&'static dyn crate::feature::Feature];

/// Defines a package's negotiation function, `$symbol` (its manifest's
/// `negotiate`), which hands the loader `handles`: each a name and a function
/// of that handle's type (`"investigations" => f as InvestigationsFn`). After
/// them, `imports [A, B]` names the package's `abi::Import` statics: each is
/// resolved from the loader's handles before any handle is registered, and
/// the first that fails refuses the negotiation with its reason. Then
/// `optional imports [C, D]` names the `Import` statics of its optional
/// imports (`[import]`'s `optional`): each is resolved when the loader hands that
/// package's library, and stays empty otherwise (`Import::try_get`). Then
/// `optional ["name", …]` names the dependencies and optional imports it can
/// do without when they are missing; it waits for any other that is missing.
/// Each of the three is left out when it is empty.
#[macro_export]
macro_rules! negotiate {
    (
        $symbol:ident,
        [$($name:literal => $handle:expr),* $(,)?]
        $(, imports [$($import:expr),* $(,)?])?
        $(, optional imports [$($optional_import:expr),* $(,)?])?
        $(, optional [$($optional:literal),* $(,)?])?
        $(,)?
    ) => {
        /// The package's negotiation function (the lab's src/plugin.rs).
        ///
        /// # Safety
        /// `negotiation` is the loader's, valid for the call.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol(negotiation: *mut $crate::plugin::Negotiation) -> i32 {
            use $crate::plugin::{ABI, ERROR_ABI, ERROR_IMPORT, ERROR_STRUCT, ERROR_VERSION, INTERFACE_VERSION, NEGOTIATED, WAIT};
            // Compiled here, against this library's lab: the structure only.
            // SAFETY: the caller's; the size is checked before any other field is read.
            let Some(n) = (unsafe { negotiation.as_mut() }) else { return ERROR_STRUCT };
            if n.struct_size != ::core::mem::size_of::<$crate::plugin::Negotiation>() {
                return ERROR_STRUCT;
            }
            if n.interface_version != INTERFACE_VERSION {
                return ERROR_VERSION;
            }
            n.interface_version = INTERFACE_VERSION;
            // SAFETY: the loader passes its build, UTF-8 of `abi_len` bytes.
            if unsafe {
                ::core::slice::from_raw_parts(n.abi, n.abi_len)
            } != ABI.as_bytes() {
                return ERROR_ABI;
            }
            // The imports, resolved from the handles of the packages imported, before any handle can run.
            let imports: &[&dyn $crate::plugin::abi::Resolve] = &[$($(&$import),*)?];
            // And the optional imports, from the handles of those available.
            let optional_imports: &[&dyn $crate::plugin::abi::Resolve] = &[$($(&$optional_import),*)?];
            if !imports.is_empty() || !optional_imports.is_empty() {
                // SAFETY: the loader's list, `imports_len` handles alive for the call.
                let packages = unsafe { $crate::plugin::imports(n) };
                let required = imports.iter().map(|i| i.resolve(packages));
                let optional = optional_imports.iter().map(|i| i.resolve_optional(packages));
                for result in required.chain(optional) {
                    if let Err(e) = result {
                        n.message.write(&e);
                        return ERROR_IMPORT;
                    }
                }
            }
            // The missing dependencies and optional imports it does without; it flags the rest and waits.
            let optional: &[&str] = &[$($($optional),*)?];
            // SAFETY: the loader's names and flags, `missing_len` of each, alive for the call.
            if unsafe { $crate::plugin::flag_required(n, optional) } {
                return WAIT;
            }
            $(
                let handle = ($handle) as *const ::core::ffi::c_void;
                // SAFETY: the loader's function, with its own map, and a NUL-terminated name.
                let code = unsafe { (n.register)(n.map, concat!($name, "\0").as_ptr().cast(), handle) };
                if code != NEGOTIATED {
                    return code;
                }
            )*
            NEGOTIATED
        }
    };
}

/// Flags each missing dependency of a negotiation that `optional` does not name, in its `required`: whether it
/// flagged any.
///
/// # Safety
/// `n` is the loader's, its `missing` names and `required` flags `missing_len` long and alive for the call.
pub unsafe fn flag_required(n: &mut Negotiation, optional: &[&str]) -> bool {
    if n.missing.is_null() || n.required.is_null() || n.missing_len == 0 {
        return false;
    }
    // SAFETY: the caller's.
    let (missing, required) = unsafe {
        (
            std::slice::from_raw_parts(n.missing, n.missing_len),
            std::slice::from_raw_parts_mut(n.required, n.missing_len),
        )
    };
    let mut any = false;
    for (name, flag) in missing.iter().zip(required) {
        // SAFETY: the loader's UTF-8 names, alive for the call.
        let name = unsafe { name.as_str() };
        if !name.is_some_and(|name| optional.contains(&name)) {
            *flag = 1;
            any = true;
        }
    }
    any
}

/// The imports' handles of a negotiation (an empty list for none).
///
/// # Safety
/// `n` is the loader's, its `imports` `imports_len` handles alive for `'a`.
pub unsafe fn imports<'a>(n: &Negotiation) -> &'a [RlPackage] {
    if n.imports.is_null() || n.imports_len == 0 {
        return &[];
    }
    // SAFETY: the caller's.
    unsafe { std::slice::from_raw_parts(n.imports, n.imports_len) }
}

/// A method handle a library registered.
#[derive(Clone, Copy)]
struct Handle(*const c_void);

// Handles are function pointers into libraries that are never unloaded.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

/// The handles one library registered, by name; the library they are in;
/// and the symbols it resolved in its imports' libraries, by package.
#[derive(Default)]
pub struct Handles {
    map: BTreeMap<String, Handle>,
    pub library: Option<&'static libloading::Library>,
    pub resolved: Vec<(String, String)>,
}

impl Handles {
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.map.keys().map(String::as_str)
    }

    /// The `investigations` handle, if the library registered it.
    pub fn investigations(&self) -> Option<InvestigationsFn> {
        // SAFETY: `negotiate!` registers this name with a function of this type.
        self.map
            .get("investigations")
            .map(|h| unsafe { std::mem::transmute::<*const c_void, InvestigationsFn>(h.0) })
    }

    /// The `features` handle, if the library registered it.
    pub fn features(&self) -> Option<FeaturesFn> {
        // SAFETY: `negotiate!` registers this name with a function of this type.
        self.map
            .get("features")
            .map(|h| unsafe { std::mem::transmute::<*const c_void, FeaturesFn>(h.0) })
    }
}

unsafe extern "C" fn register(map: *mut c_void, name: *const c_char, handle: *const c_void) -> i32 {
    // SAFETY: `map` is the `Handles` `negotiate` passed, and `name` a C string.
    let (map, name) = unsafe { (&mut *(map as *mut Handles), CStr::from_ptr(name)) };
    let Ok(name) = name.to_str() else {
        return ERROR_HANDLE;
    };
    if map.map.contains_key(name) {
        return ERROR_HANDLE;
    }
    map.map.insert(name.to_string(), Handle(handle));
    NEGOTIATED
}

/// What a library answered: its handles and the missing dependencies it does without, or the missing dependencies
/// it waits for.
pub enum Negotiated {
    Active(Handles, Vec<String>),
    Wait(Vec<String>),
}

/// The loader's side: calls a library's negotiation function, handing it the
/// names of its `missing` dependencies, and returns what it answered, or why
/// it refused.
///
/// # Safety
/// `negotiate` is a library's function of the type `NegotiateFn`, and
/// `imports` the handles of its imports' libraries.
pub unsafe fn negotiate(
    negotiate: NegotiateFn,
    imports: &[RlPackage],
    missing: &[&str],
) -> Result<Negotiated, String> {
    let mut handles = Handles::default();
    let mut message = [0u8; 1024];
    let names: Vec<RlStr> = missing.iter().map(|m| RlStr::borrowed(m)).collect();
    let mut required = vec![0u8; missing.len()];
    let mut negotiation = Negotiation {
        struct_size: size_of::<Negotiation>(),
        interface_version: INTERFACE_VERSION,
        abi: ABI.as_ptr(),
        abi_len: ABI.len(),
        map: &mut handles as *mut Handles as *mut c_void,
        register,
        imports: imports.as_ptr(),
        imports_len: imports.len(),
        message: RlBuffer::new(&mut message),
        missing: names.as_ptr(),
        missing_len: names.len(),
        required: required.as_mut_ptr(),
    };
    // SAFETY: the caller's.
    let code = unsafe { negotiate(&mut negotiation) };
    let waits_for: Vec<String> = missing
        .iter()
        .zip(&required)
        .filter(|(_, flag)| **flag != 0)
        .map(|(name, _)| name.to_string())
        .collect();
    match code {
        NEGOTIATED if negotiation.interface_version != INTERFACE_VERSION => Err(format!(
            "it answered interface version {}, and this lab speaks {INTERFACE_VERSION}; rebuild it",
            negotiation.interface_version
        )),
        NEGOTIATED if !waits_for.is_empty() => Err(format!(
            "it negotiated, and flagged a dependency it cannot do without ({})",
            waits_for.join(", ")
        )),
        NEGOTIATED => {
            let unavailable = missing.iter().map(|m| m.to_string()).collect();
            Ok(Negotiated::Active(handles, unavailable))
        }
        WAIT if waits_for.is_empty() => {
            Err("it waits, and flagged no dependency it cannot do without".into())
        }
        WAIT => Ok(Negotiated::Wait(waits_for)),
        ERROR_STRUCT => Err("it does not know this lab's negotiation structure; rebuild it".into()),
        ERROR_VERSION => Err(format!(
            "it does not speak interface version {INTERFACE_VERSION}; rebuild it"
        )),
        ERROR_ABI => Err(format!(
            "it was built against another build of the lab (this one is {ABI}); rebuild it"
        )),
        ERROR_HANDLE => Err("it registered a handle twice".into()),
        ERROR_IMPORT => Err(format!(
            "it could not resolve an import: {}",
            negotiation.message.text()
        )),
        code => Err(format!("it refused (code {code})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> &'static [&'static dyn Investigation] {
        &[]
    }

    fn no_features() -> &'static [&'static dyn crate::feature::Feature] {
        &[]
    }

    crate::negotiate!(good, ["investigations" => none as InvestigationsFn]);
    crate::negotiate!(with_features, ["investigations" => none as InvestigationsFn, "features" => no_features as FeaturesFn]);
    crate::negotiate!(twice, ["investigations" => none as InvestigationsFn, "investigations" => none as InvestigationsFn]);

    /// A library of another build: it checks against a fingerprint of its own.
    unsafe extern "C" fn other_build(n: *mut Negotiation) -> i32 {
        let n = unsafe { &mut *n };
        if unsafe { std::slice::from_raw_parts(n.abi, n.abi_len) } != b"0.1.0/another build" {
            ERROR_ABI
        } else {
            NEGOTIATED
        }
    }

    /// A library of another interface version: it registers its handle and answers 1.
    unsafe extern "C" fn version_one(n: *mut Negotiation) -> i32 {
        let n = unsafe { &mut *n };
        n.interface_version = 1;
        let handle = none as InvestigationsFn as *const c_void;
        unsafe { (n.register)(n.map, c"investigations".as_ptr(), handle) }
    }

    // A library that does without the dependency `n`.
    crate::negotiate!(without_n, ["investigations" => none as InvestigationsFn], optional ["n"]);

    /// A library that answers `NEGOTIATED` and flags a dependency anyway.
    unsafe extern "C" fn flags_and_negotiates(n: *mut Negotiation) -> i32 {
        let n = unsafe { &mut *n };
        unsafe { flag_required(n, &[]) };
        NEGOTIATED
    }

    /// A library that answers `WAIT` and flags nothing.
    unsafe extern "C" fn waits_for_nothing(_: *mut Negotiation) -> i32 {
        WAIT
    }

    /// What a library answered, or its error.
    fn answer(f: NegotiateFn, missing: &[&str]) -> Result<Negotiated, String> {
        unsafe { negotiate(f, &[], missing) }
    }

    /// A library's handles, from an answer that must be `Active`.
    fn active(answer: Result<Negotiated, String>) -> (Handles, Vec<String>) {
        match answer {
            Ok(Negotiated::Active(handles, unavailable)) => (handles, unavailable),
            Ok(Negotiated::Wait(w)) => panic!("it waits for {w:?}"),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn refuses_another_interface_version() {
        let error = answer(version_one, &[]).err().unwrap();
        assert!(error.contains("interface version 1"), "{error}");
    }

    #[test]
    fn negotiates() {
        let (handles, unavailable) = active(answer(good, &[]));
        assert_eq!(handles.names().collect::<Vec<_>>(), ["investigations"]);
        assert!(handles.investigations().unwrap()().is_empty() && unavailable.is_empty());
        // `features` is optional: a library without it has none.
        assert!(handles.features().is_none());
        let (handles, _) = active(answer(with_features, &[]));
        assert_eq!(
            handles.names().collect::<Vec<_>>(),
            ["features", "investigations"]
        );
        assert!(handles.features().unwrap()().is_empty());
        assert!(answer(twice, &[]).err().unwrap().contains("twice"));
        assert!(
            answer(other_build, &[])
                .err()
                .unwrap()
                .contains("another build")
        );
    }

    #[test]
    fn a_missing_dependency_is_optional_or_waited_for() {
        // Named optional: active, and told what it does without.
        let (handles, unavailable) = active(answer(without_n, &["n"]));
        assert_eq!(handles.names().collect::<Vec<_>>(), ["investigations"]);
        assert_eq!(unavailable, ["n"]);
        // Any other: it waits for it alone, and registers nothing.
        match answer(without_n, &["n", "m"]) {
            Ok(Negotiated::Wait(waits_for)) => assert_eq!(waits_for, ["m"]),
            _ => panic!("it does not wait for `m`"),
        }
        match answer(good, &["n"]) {
            Ok(Negotiated::Wait(waits_for)) => assert_eq!(waits_for, ["n"]),
            _ => panic!("it does not wait for `n`"),
        }
    }

    #[test]
    fn refuses_an_answer_that_contradicts_its_flags() {
        let error = answer(flags_and_negotiates, &["n"]).err().unwrap();
        assert!(error.contains("flagged a dependency"), "{error}");
        let error = answer(waits_for_nothing, &["n"]).err().unwrap();
        assert!(error.contains("flagged no dependency"), "{error}");
    }
}
