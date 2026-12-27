//! The modules of Meson that the packages of the fleet import.

pub mod fs;
pub mod i18n;
pub mod pkgconfig;
pub mod python;
pub mod rust_mod;
pub mod wayland;

use crate::vm::VM;

pub(crate) const SUPPORTED: &[&str] = &["fs", "i18n", "pkgconfig", "python", "rust", "wayland"];

/// The others of Meson 1.12.
pub(crate) const UNSUPPORTED: &[&str] = &[
    "cmake", "codegen", "cuda", "dlang", "external_project", "gnome", "hotdoc", "icestorm", "java", "keyval", "modtest",
    "python3", "qt4", "qt5", "qt6", "simd", "snippets", "sourceset", "windows",
];

pub fn register_methods(vm: &mut VM) {
    fs::register(vm);
    pkgconfig::register(vm);
    python::register(vm);
    rust_mod::register(vm);
    i18n::register(vm);
    wayland::register(vm);
}
