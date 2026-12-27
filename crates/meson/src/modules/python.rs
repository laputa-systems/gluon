/// Python module: find_installation, and extension_module of the old python3 module.
use crate::builtins::functions::builtin_shared_module;
use crate::objects::*;
use crate::vm::*;

pub fn register(vm: &mut VM) {
    // python.find_installation and python.find_python (alias)
    vm.method_registry.insert(
        ("module".to_string(), "python.find_installation".to_string()),
        python_find_installation,
    );
    vm.method_registry.insert(
        ("module".to_string(), "python.find_python".to_string()),
        python_find_installation,
    );
    // python3.find_installation and python3.find_python (alias)
    vm.method_registry.insert(
        (
            "module".to_string(),
            "python3.find_installation".to_string(),
        ),
        python_find_installation,
    );
    vm.method_registry.insert(
        ("module".to_string(), "python3.find_python".to_string()),
        python_find_installation,
    );
    vm.method_registry.insert(
        ("module".to_string(), "python3.extension_module".to_string()),
        python3_extension_module,
    );
}

fn python_find_installation(
    _vm: &mut VM,
    _obj: &Object,
    args: &[CallArg],
) -> Result<Object, String> {
    let name = VM::get_arg_str(args, "name", 0).unwrap_or("python3");
    let required = VM::get_arg_bool(args, "required", true);
    let modules = VM::get_arg_string_array(args, "modules");
    let disabler = VM::get_arg_bool(args, "disabler", false);

    // Try to find python
    let candidates = if name.is_empty() || name == "python3" {
        vec!["python3", "python"]
    } else {
        vec![name]
    };

    for candidate in &candidates {
        let output = std::process::Command::new(candidate)
            .args(["--version"])
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                let version_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let version = version_str
                    .strip_prefix("Python ")
                    .unwrap_or(&version_str)
                    .to_string();

                // Check required modules if specified. A missing module makes
                // the installation not found when required is false, and an
                // error when required is true.
                if !modules.is_empty() {
                    let mut missing = Vec::new();
                    for module in &modules {
                        let check = std::process::Command::new(candidate)
                            .args(["-c", &format!("import {}", module)])
                            .output();
                        let present = matches!(check, Ok(ref out) if out.status.success());
                        if !present {
                            missing.push(module.clone());
                        }
                    }
                    if !missing.is_empty() {
                        if required {
                            return Err(format!(
                                "Python installation '{}' is missing modules: {}",
                                candidate,
                                missing.join(", ")
                            ));
                        }
                        return Ok(not_found(candidate, disabler));
                    }
                }

                let search = std::env::var_os("PATH");
                let path = crate::tool_path::find(std::ffi::OsStr::new(candidate), search.as_deref())
                    .map_or_else(|| candidate.to_string(), |path| path.to_string_lossy().into_owned());

                return Ok(Object::ExternalProgram(ExternalProgramData {
                    name: candidate.to_string(),
                    path,
                    found: true,
                    version: Some(version),
                }));
            }
        }
    }

    if required {
        Err(format!("Python installation '{}' not found", name))
    } else {
        Ok(not_found(name, disabler))
    }
}

fn not_found(name: &str, disabler: bool) -> Object {
    if disabler {
        return Object::Disabler;
    }
    Object::ExternalProgram(ExternalProgramData { name: name.to_string(), path: String::new(), found: false, version: None })
}

/// A shared module with the file name that Python looks for.
fn python3_extension_module(vm: &mut VM, _obj: &Object, args: &[CallArg]) -> Result<Object, String> {
    let mut call = args.to_vec();
    for (name, value) in [("name_prefix", ""), ("name_suffix", "so")] {
        call.push(CallArg { name: Some(name.to_string()), value: Object::String(value.to_string()) });
    }
    builtin_shared_module(vm, &call)
}
