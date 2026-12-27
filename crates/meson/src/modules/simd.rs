/// SIMD module: a static library for each instruction set that the compiler knows.
use crate::builtins::functions::builtin_static_library;
use crate::objects::*;
use crate::vm::*;

const SETS: &[(&str, &str)] = &[
    ("mmx", "-mmmx"),
    ("sse", "-msse"),
    ("sse2", "-msse2"),
    ("sse3", "-msse3"),
    ("ssse3", "-mssse3"),
    ("sse41", "-msse4.1"),
    ("sse42", "-msse4.2"),
    ("avx", "-mavx"),
    ("avx2", "-mavx2"),
    ("neon", "-mfpu=neon"),
];

pub fn register(vm: &mut VM) {
    vm.method_registry
        .insert(("module".to_string(), "simd.check".to_string()), simd_check);
}

fn simd_check(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let name = match VM::get_positional_args(args).first() {
        Some(Object::String(name)) => name.clone(),
        _ => return Err("simd.check: the first argument must be a name".to_string()),
    };
    let Some(Object::Compiler(compiler)) = VM::get_arg_value(args, "compiler") else {
        return Err("simd.check: \"compiler\" is required".to_string());
    };
    let language_args = format!("{}_args", compiler.language);
    let is_set = |name: &str| SETS.iter().any(|(set, _)| *set == name);
    // The others are those of static_library().
    let common: Vec<CallArg> = args
        .iter()
        .filter(|arg| arg.name.as_deref().is_some_and(|name| !is_set(name) && name != "compiler" && name != language_args))
        .cloned()
        .collect();
    let given = VM::get_arg_string_array(args, &language_args);

    let mut libraries = Vec::new();
    let found = ConfigData::new();
    for (set, flag) in SETS {
        let Some(sources) = VM::get_arg_value(args, set) else {
            continue;
        };
        if !crate::compilers::has_arguments(compiler, &[flag.to_string()]) {
            continue;
        }
        found
            .values
            .borrow_mut()
            .insert(format!("HAVE_{}", set.to_uppercase()), (Object::Int(1), Some(format!("Compiler supports {set}."))));
        let flags = given.iter().cloned().chain([flag.to_string()]).map(Object::String).collect();
        let mut call = vec![CallArg { name: None, value: Object::String(format!("{name}_{set}")) }];
        call.extend(common.iter().cloned());
        call.push(CallArg { name: Some("sources".to_string()), value: sources.clone() });
        call.push(CallArg { name: Some(language_args.clone()), value: Object::Array(flags) });
        libraries.push(builtin_static_library(vm, &call)?);
    }
    Ok(Object::Array(vec![Object::Array(libraries), Object::ConfigurationData(found)]))
}
